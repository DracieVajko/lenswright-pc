//! Lossless disk-streamed MoE expert cache.
//!
//! This is the Lenswright prototype of OpenBMB's Lookahead Expert Scheduling
//! (LES) idea, written without dependencies:
//!
//! - routed experts live in a file and are read on demand;
//! - each MoE layer owns a fixed bank of slots in RAM;
//! - decode looks up the *real* router output (never a prediction);
//! - the next layer's experts may be prefetched into free slots;
//! - a wrong prediction costs a read, never accuracy.
//!
//! The cache is deliberately independent of a tensor runtime. `llama.cpp-omni`
//! already implements the real kernels; this crate is the testable scheduling
//! core for a future Rust backend and a reference for the port.

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::path::Path;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct ExpertKey {
    pub layer: u16,
    pub expert: u16,
}

#[derive(Clone, Debug)]
pub struct ExpertMeta {
    pub key: ExpertKey,
    pub offset: u64,
    pub len: u64,
}

pub struct ExpertIndex {
    entries: Vec<ExpertMeta>,
    by_key: HashMap<ExpertKey, usize>,
}

impl ExpertIndex {
    pub fn new(entries: Vec<ExpertMeta>) -> Self {
        let mut by_key = HashMap::with_capacity(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            by_key.insert(entry.key, i);
        }
        Self { entries, by_key }
    }

    pub fn get(&self, key: ExpertKey) -> Option<&ExpertMeta> {
        self.by_key.get(&key).map(|&i| &self.entries[i])
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[ExpertMeta] {
        &self.entries
    }
}

/// Reads an expert's bytes at a file offset.
pub trait ExpertReader {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()>;
}

pub struct FileReader {
    file: File,
}

impl FileReader {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Ok(Self {
            file: File::open(path)?,
        })
    }
}

#[cfg(unix)]
impl ExpertReader for FileReader {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        use std::os::unix::fs::FileExt;
        self.file.read_exact_at(buf, offset)
    }
}

#[cfg(windows)]
impl ExpertReader for FileReader {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        use std::os::windows::fs::FileExt;
        let mut done = 0usize;
        while done < buf.len() {
            let n = self
                .file
                .seek_read(&mut buf[done..], offset + done as u64)?;
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "expert read hit EOF",
                ));
            }
            done += n;
        }
        Ok(())
    }
}

/// Expert reader over a read-only memory mapping.
///
/// The mapping avoids one syscall per expert read and lets the engine prefetch
/// or release whole layer ranges (see `lw-mmap`). The copy into `buf` is
/// required by the [ExpertReader] contract.
#[cfg(feature = "mmap")]
pub struct MappedReader {
    model: lw_mmap::MappedModel,
}

#[cfg(feature = "mmap")]
impl MappedReader {
    pub fn open(path: impl AsRef<Path>, strategy: lw_mmap::MapStrategy) -> io::Result<Self> {
        Ok(Self {
            model: lw_mmap::MappedModel::open(path, strategy)?,
        })
    }

    pub fn prefetch(&self, offset: u64, len: usize) -> io::Result<()> {
        self.model.prefetch(offset as usize, len)
    }

    pub fn release(&self, offset: u64, len: usize) -> io::Result<()> {
        self.model.release(offset as usize, len)
    }

    pub fn len(&self) -> usize {
        self.model.len()
    }

    pub fn is_empty(&self) -> bool {
        self.model.is_empty()
    }
}

#[cfg(feature = "mmap")]
impl ExpertReader for MappedReader {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        let bytes = self.model.bytes();
        let start = usize::try_from(offset).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "offset does not fit usize")
        })?;
        let end = start
            .checked_add(buf.len())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "range overflow"))?;
        if end > bytes.len() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "expert read hit the end of the mapping",
            ));
        }
        buf.copy_from_slice(&bytes[start..end]);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CacheStats {
    pub demand_hits: u64,
    pub demand_misses: u64,
    pub prefetch_hits: u64,
    pub prefetch_loads: u64,
    pub prefetch_skips: u64,
    pub evictions: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct CacheConfig {
    pub layers: u16,
    pub slots_per_layer: usize,
    pub expert_bytes: usize,
}

impl CacheConfig {
    pub fn validate(&self, top_k: usize) -> Result<(), String> {
        if self.layers == 0 {
            return Err("layers must be > 0".into());
        }
        if self.expert_bytes == 0 {
            return Err("expert_bytes must be > 0".into());
        }
        if self.slots_per_layer < top_k.max(1) {
            return Err(format!(
                "slots_per_layer {} is below top_k {}",
                self.slots_per_layer, top_k
            ));
        }
        Ok(())
    }

    pub fn resident_bytes(&self) -> usize {
        self.layers as usize * self.slots_per_layer * self.expert_bytes
    }
}

#[derive(Clone, Debug)]
struct Slot {
    key: Option<ExpertKey>,
    data: Vec<u8>,
    age: u64,
}

pub struct ExpertCache {
    config: CacheConfig,
    slots: Vec<Vec<Slot>>,
    clock: u64,
    stats: CacheStats,
}

impl ExpertCache {
    pub fn new(config: CacheConfig) -> Result<Self, String> {
        config.validate(1)?;
        let slots = (0..config.layers)
            .map(|_| {
                (0..config.slots_per_layer)
                    .map(|_| Slot {
                        key: None,
                        data: vec![0u8; config.expert_bytes],
                        age: 0,
                    })
                    .collect()
            })
            .collect();
        Ok(Self {
            config,
            slots,
            clock: 0,
            stats: CacheStats::default(),
        })
    }

    pub fn config(&self) -> CacheConfig {
        self.config
    }

    pub fn stats(&self) -> CacheStats {
        self.stats
    }

    pub fn resident_bytes(&self) -> usize {
        self.config.resident_bytes()
    }

    pub fn is_resident(&self, key: ExpertKey) -> bool {
        self.layer(key.layer)
            .iter()
            .any(|slot| slot.key == Some(key))
    }

    fn layer(&self, layer: u16) -> &[Slot] {
        &self.slots[layer as usize]
    }

    fn touch(&mut self, key: ExpertKey) -> bool {
        self.clock += 1;
        let now = self.clock;
        for slot in &mut self.slots[key.layer as usize] {
            if slot.key == Some(key) {
                slot.age = now;
                return true;
            }
        }
        false
    }

    fn pick_slot(&mut self, layer: u16) -> usize {
        let slots = &mut self.slots[layer as usize];
        if let Some(i) = slots.iter().position(|slot| slot.key.is_none()) {
            return i;
        }
        let (i, _) = slots
            .iter()
            .enumerate()
            .min_by_key(|(_, slot)| slot.age)
            .expect("non-empty slot bank");
        self.stats.evictions += 1;
        i
    }

    /// Load an expert if it is not resident. This is the demand path.
    pub fn ensure(
        &mut self,
        key: ExpertKey,
        meta: &ExpertMeta,
        reader: &dyn ExpertReader,
    ) -> io::Result<()> {
        if self.touch(key) {
            self.stats.demand_hits += 1;
            return Ok(());
        }
        self.stats.demand_misses += 1;
        self.load(key, meta, reader)
    }

    /// Try to load an expert before it is needed. Never evicts a demand slot.
    pub fn prefetch(
        &mut self,
        key: ExpertKey,
        meta: &ExpertMeta,
        reader: &dyn ExpertReader,
    ) -> io::Result<bool> {
        if self.touch(key) {
            self.stats.prefetch_hits += 1;
            return Ok(true);
        }
        let free = self.slots[key.layer as usize]
            .iter()
            .position(|slot| slot.key.is_none());
        match free {
            Some(_) => {
                self.load(key, meta, reader)?;
                self.stats.prefetch_loads += 1;
                Ok(true)
            }
            None => {
                self.stats.prefetch_skips += 1;
                Ok(false)
            }
        }
    }

    fn load(
        &mut self,
        key: ExpertKey,
        meta: &ExpertMeta,
        reader: &dyn ExpertReader,
    ) -> io::Result<()> {
        if meta.len as usize != self.config.expert_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "expert {:?} is {} bytes, cache expects {}",
                    key, meta.len, self.config.expert_bytes
                ),
            ));
        }
        let idx = self.pick_slot(key.layer);
        self.clock += 1;
        let now = self.clock;
        let slot = &mut self.slots[key.layer as usize][idx];
        reader.read_exact_at(meta.offset, &mut slot.data)?;
        slot.key = Some(key);
        slot.age = now;
        Ok(())
    }

    /// Decode one layer: load the real router output, then prefetch the next
    /// layer's predicted experts. Predictions never replace the real set.
    pub fn decode_layer(
        &mut self,
        layer: u16,
        actual_experts: &[u16],
        index: &ExpertIndex,
        reader: &dyn ExpertReader,
        predicted_next: &[u16],
    ) -> io::Result<()> {
        for &expert in actual_experts {
            let key = ExpertKey { layer, expert };
            let meta = index.get(key).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, format!("missing meta for {key:?}"))
            })?;
            self.ensure(key, meta, reader)?;
        }
        for &expert in predicted_next {
            let key = ExpertKey {
                layer: layer.saturating_add(1),
                expert,
            };
            if let Some(meta) = index.get(key) {
                self.prefetch(key, meta, reader)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MemReader {
        data: Vec<u8>,
    }

    impl ExpertReader for MemReader {
        fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
            let start = offset as usize;
            let end = start + buf.len();
            if end > self.data.len() {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short read"));
            }
            buf.copy_from_slice(&self.data[start..end]);
            Ok(())
        }
    }

    fn fixture(
        layers: u16,
        experts_per_layer: u16,
        expert_bytes: usize,
    ) -> (ExpertIndex, MemReader) {
        let mut entries = Vec::new();
        let mut data = vec![0u8; layers as usize * experts_per_layer as usize * expert_bytes];
        for layer in 0..layers {
            for expert in 0..experts_per_layer {
                let offset = ((layer as usize * experts_per_layer as usize + expert as usize)
                    * expert_bytes) as u64;
                for (i, byte) in data[offset as usize..offset as usize + expert_bytes]
                    .iter_mut()
                    .enumerate()
                {
                    *byte = (layer as u8)
                        .wrapping_mul(31)
                        .wrapping_add(expert as u8)
                        .wrapping_add(i as u8);
                }
                entries.push(ExpertMeta {
                    key: ExpertKey { layer, expert },
                    offset,
                    len: expert_bytes as u64,
                });
            }
        }
        (ExpertIndex::new(entries), MemReader { data })
    }

    fn key(layer: u16, expert: u16) -> ExpertKey {
        ExpertKey { layer, expert }
    }

    #[test]
    fn index_finds_each_expert() {
        let (index, _) = fixture(2, 4, 8);
        assert_eq!(index.len(), 8);
        assert_eq!(index.get(key(1, 3)).unwrap().key, key(1, 3));
        assert!(index.get(key(2, 0)).is_none());
    }

    #[test]
    fn lru_evicts_the_oldest_slot() {
        let (index, reader) = fixture(1, 4, 4);
        let mut cache = ExpertCache::new(CacheConfig {
            layers: 1,
            slots_per_layer: 2,
            expert_bytes: 4,
        })
        .unwrap();
        for expert in [0, 1] {
            cache
                .ensure(key(0, expert), index.get(key(0, expert)).unwrap(), &reader)
                .unwrap();
        }
        cache
            .ensure(key(0, 2), index.get(key(0, 2)).unwrap(), &reader)
            .unwrap();
        assert!(!cache.is_resident(key(0, 0)));
        assert!(cache.is_resident(key(0, 1)));
        assert!(cache.is_resident(key(0, 2)));
        assert_eq!(cache.stats().evictions, 1);
    }

    #[test]
    fn prefetch_turns_a_demand_miss_into_a_hit() {
        let (index, reader) = fixture(2, 8, 4);
        let mut cache = ExpertCache::new(CacheConfig {
            layers: 2,
            slots_per_layer: 8,
            expert_bytes: 4,
        })
        .unwrap();
        cache
            .prefetch(key(1, 5), index.get(key(1, 5)).unwrap(), &reader)
            .unwrap();
        cache
            .ensure(key(1, 5), index.get(key(1, 5)).unwrap(), &reader)
            .unwrap();
        cache
            .prefetch(key(1, 5), index.get(key(1, 5)).unwrap(), &reader)
            .unwrap();
        assert_eq!(cache.stats().prefetch_loads, 1);
        assert_eq!(cache.stats().prefetch_hits, 1);
        assert_eq!(cache.stats().demand_hits, 1);
        assert_eq!(cache.stats().demand_misses, 0);
    }

    #[test]
    fn prefetch_never_evicts_and_never_blocks_demand() {
        let (index, reader) = fixture(1, 4, 4);
        let mut cache = ExpertCache::new(CacheConfig {
            layers: 1,
            slots_per_layer: 2,
            expert_bytes: 4,
        })
        .unwrap();
        for expert in [0, 1] {
            cache
                .ensure(key(0, expert), index.get(key(0, expert)).unwrap(), &reader)
                .unwrap();
        }
        let prefetched = cache
            .prefetch(key(0, 2), index.get(key(0, 2)).unwrap(), &reader)
            .unwrap();
        assert!(!prefetched);
        assert_eq!(cache.stats().prefetch_skips, 1);
        assert!(cache.is_resident(key(0, 0)));
        assert!(cache.is_resident(key(0, 1)));

        cache
            .ensure(key(0, 2), index.get(key(0, 2)).unwrap(), &reader)
            .unwrap();
        assert!(cache.is_resident(key(0, 2)));
        assert_eq!(cache.stats().evictions, 1);
    }

    #[test]
    fn wrong_prediction_does_not_change_the_real_layer() {
        let (index, reader) = fixture(2, 8, 4);
        let mut cache = ExpertCache::new(CacheConfig {
            layers: 2,
            slots_per_layer: 8,
            expert_bytes: 4,
        })
        .unwrap();
        let actual = [0u16, 1, 2, 3, 4, 5, 6, 7];
        cache
            .decode_layer(0, &actual, &index, &reader, &[7, 6, 5])
            .unwrap();
        for expert in actual {
            assert!(cache.is_resident(key(0, expert)));
        }
        // Predicted experts live in layer 1 and are only prefetched.
        assert!(cache.is_resident(key(1, 7)));
        assert_eq!(cache.stats().demand_misses, 8);
    }

    #[cfg(feature = "mmap")]
    #[test]
    fn mapped_reader_serves_experts_and_prefetches() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("lenswright-moe-mmap-{stamp}.bin"));
        let data: Vec<u8> = (0..4096).map(|i| (i % 253) as u8).collect();
        std::fs::write(&path, &data).unwrap();
        let reader = MappedReader::open(&path, lw_mmap::MapStrategy::LowMemory).unwrap();
        assert_eq!(reader.len(), data.len());
        let mut buf = [0u8; 32];
        reader.read_exact_at(100, &mut buf).unwrap();
        assert_eq!(&buf[..], &data[100..132]);
        assert!(reader
            .read_exact_at(data.len() as u64 - 8, &mut buf)
            .is_err());
        reader.prefetch(0, 4096).unwrap();
        reader.release(0, 4096).unwrap();
        reader.read_exact_at(0, &mut buf).unwrap();
        assert_eq!(&buf[..], &data[..32]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn resident_budget_is_deterministic() {
        let config = CacheConfig {
            layers: 40,
            slots_per_layer: 16,
            expert_bytes: 1_400_000,
        };
        assert_eq!(config.resident_bytes(), 40 * 16 * 1_400_000);
        assert!(config.validate(8).is_ok());
        assert!(config.validate(17).is_err());
    }
}
