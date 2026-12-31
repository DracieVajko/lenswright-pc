//! Storage-backed model mapping with explicit residency control.
//!
//! This is the Rust side of the "model size is not RAM residency" approach
//! described by public on-device runners: map the GGUF read-only, optionally
//! populate it (standard mode) or leave it demand-paged (low-memory mode), and
//! tell the kernel which layer range is needed next or can be dropped again.
//!
//! The mapping is read-only and private, so `DONTNEED` never changes file
//! contents; it only drops clean pages that can be re-read from storage.

use std::fs::File;
use std::path::{Path, PathBuf};

use memmap2::{Mmap, MmapOptions};

/// How eagerly the file is brought into RAM at open time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MapStrategy {
    /// Pre-populate the mapping (`MAP_POPULATE` on Unix). Fastest, highest RAM.
    Standard,
    /// Demand-paged mapping with random-access advice. Lowest RAM.
    LowMemory,
}

/// Kernel advice for a byte range of the mapping.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RangeAdvice {
    /// The range will be needed soon: prefetch it.
    WillNeed,
    /// No locality within the range.
    Random,
    /// Forward sequential access.
    Sequential,
    /// Drop clean pages; they are re-read from storage on the next access.
    DontNeed,
}

impl RangeAdvice {
    /// `None` for `DontNeed`, which memmap2 does not expose and which is
    /// issued through `madvise` directly.
    #[cfg(unix)]
    fn to_memmap(self) -> Option<memmap2::Advice> {
        match self {
            RangeAdvice::WillNeed => Some(memmap2::Advice::WillNeed),
            RangeAdvice::Random => Some(memmap2::Advice::Random),
            RangeAdvice::Sequential => Some(memmap2::Advice::Sequential),
            RangeAdvice::DontNeed => None,
        }
    }
}

#[derive(Debug)]
pub struct MappedModel {
    path: PathBuf,
    map: Mmap,
}

impl MappedModel {
    /// Map a model file read-only. Empty files are rejected because an empty
    /// mapping is invalid on most platforms.
    pub fn open(path: impl AsRef<Path>, strategy: MapStrategy) -> std::io::Result<Self> {
        let path = path.as_ref();
        let file = File::open(path)?;
        if file.metadata()?.len() == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "cannot map an empty file",
            ));
        }
        #[allow(unused_mut)]
        let mut options = MmapOptions::new();
        #[cfg(unix)]
        if strategy == MapStrategy::Standard {
            options.populate();
        }
        #[cfg(not(unix))]
        let _ = strategy;
        // SAFETY: the mapping is read-only and private; the file handle stays
        // open for the duration of `map` and the mapping is independent of it.
        let map = unsafe { options.map(&file)? };
        let mapped = Self {
            path: path.to_path_buf(),
            map,
        };
        if strategy == MapStrategy::LowMemory {
            mapped.advise(0, mapped.len(), RangeAdvice::Random)?;
        }
        Ok(mapped)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn bytes(&self) -> &[u8] {
        &self.map
    }

    /// Hint the kernel about a range. `len` is clamped to the end of the
    /// mapping; an offset past the end is an error. On non-Unix platforms this
    /// validates the range and does nothing else.
    pub fn advise(&self, offset: usize, len: usize, advice: RangeAdvice) -> std::io::Result<()> {
        if offset > self.len() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("offset {offset} is past the mapping end {}", self.len()),
            ));
        }
        let len = len.min(self.len() - offset);
        if len == 0 {
            return Ok(());
        }
        #[cfg(unix)]
        {
            match advice.to_memmap() {
                Some(kind) => self
                    .map
                    .advise_range(kind, offset, len)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?,
                None => {
                    // SAFETY: the range was validated against the mapping.
                    let rc = unsafe {
                        libc::madvise(
                            self.map.as_ptr().add(offset) as *mut libc::c_void,
                            len,
                            libc::MADV_DONTNEED,
                        )
                    };
                    if rc != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
            }
        }
        #[cfg(not(unix))]
        let _ = advice;
        Ok(())
    }

    /// Prefetch a layer range before decoding it.
    pub fn prefetch(&self, offset: usize, len: usize) -> std::io::Result<()> {
        self.advise(offset, len, RangeAdvice::WillNeed)
    }

    /// Release a layer range after decoding it.
    pub fn release(&self, offset: usize, len: usize) -> std::io::Result<()> {
        self.advise(offset, len, RangeAdvice::DontNeed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn sample(size: usize) -> (PathBuf, Vec<u8>) {
        // Tests run side by side and can read the same time.
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "lenswright-mmap-{stamp}-{}.bin",
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let data: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        let mut file = File::create(&path).unwrap();
        file.write_all(&data).unwrap();
        (path, data)
    }

    #[test]
    fn maps_the_file_in_both_strategies() {
        let (path, data) = sample(1 << 20);
        for strategy in [MapStrategy::Standard, MapStrategy::LowMemory] {
            let mapped = MappedModel::open(&path, strategy).unwrap();
            assert_eq!(mapped.len(), data.len());
            assert_eq!(mapped.bytes(), data.as_slice());
            assert_eq!(mapped.path(), path);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn advise_validates_and_clamps() {
        let (path, data) = sample(64 * 1024);
        let mapped = MappedModel::open(&path, MapStrategy::LowMemory).unwrap();
        mapped.prefetch(0, 4096).unwrap();
        mapped.release(0, 4096).unwrap();
        // Clamped to the end, not an error.
        mapped.prefetch(data.len() - 10, 1 << 20).unwrap();
        mapped
            .advise(data.len(), 0, RangeAdvice::Sequential)
            .unwrap();
        assert!(mapped.prefetch(data.len() + 1, 4).is_err());
        // Dropping pages must never change what reads return.
        assert_eq!(mapped.bytes(), data.as_slice());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn empty_or_missing_files_are_errors() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let empty = std::env::temp_dir().join(format!("lenswright-mmap-empty-{stamp}.bin"));
        File::create(&empty).unwrap();
        assert!(MappedModel::open(&empty, MapStrategy::LowMemory).is_err());
        assert!(MappedModel::open(empty.with_extension("missing"), MapStrategy::Standard).is_err());
        std::fs::remove_file(empty).unwrap();
    }
}
