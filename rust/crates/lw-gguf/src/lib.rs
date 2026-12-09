//! Minimal, allocation-bounded GGUF reader.
//!
//! This parses the header, metadata and tensor directory only; tensor data is
//! never read. That is enough for preflight (quantization, architecture,
//! context length, parameter count) and keeps memory flat on multi-gigabyte
//! files.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

const GGUF_MAGIC: u32 = 0x4655_4747; // "GGUF" little-endian
const MAX_STRING: u64 = 1 << 20;
const MAX_ARRAY: u64 = 1 << 20;
const MAX_TENSORS: u64 = 1 << 20;
const MAX_DIMS: u32 = 8;

#[derive(Debug)]
pub enum GgufError {
    Io(std::io::Error),
    BadMagic(u32),
    UnsupportedVersion(u32),
    TooLarge(&'static str),
    BadType(u32),
    UnexpectedEof,
}

impl fmt::Display for GgufError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GgufError::Io(e) => write!(f, "io: {e}"),
            GgufError::BadMagic(m) => write!(f, "not a GGUF file (magic {m:#010x})"),
            GgufError::UnsupportedVersion(v) => write!(f, "unsupported GGUF version {v}"),
            GgufError::TooLarge(what) => write!(f, "GGUF field too large: {what}"),
            GgufError::BadType(t) => write!(f, "unknown GGUF metadata type {t}"),
            GgufError::UnexpectedEof => write!(f, "unexpected end of GGUF file"),
        }
    }
}

impl std::error::Error for GgufError {}

impl From<std::io::Error> for GgufError {
    fn from(value: std::io::Error) -> Self {
        if value.kind() == std::io::ErrorKind::UnexpectedEof {
            GgufError::UnexpectedEof
        } else {
            GgufError::Io(value)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum MetaValue {
    U8(u8),
    I8(i8),
    U16(u16),
    I16(i16),
    U32(u32),
    I32(i32),
    F32(f32),
    Bool(bool),
    String(String),
    Array(Vec<MetaValue>),
    U64(u64),
    I64(i64),
    F64(f64),
}

impl MetaValue {
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            MetaValue::U8(v) => Some(*v as u64),
            MetaValue::U16(v) => Some(*v as u64),
            MetaValue::U32(v) => Some(*v as u64),
            MetaValue::U64(v) => Some(*v),
            MetaValue::I8(v) if *v >= 0 => Some(*v as u64),
            MetaValue::I16(v) if *v >= 0 => Some(*v as u64),
            MetaValue::I32(v) if *v >= 0 => Some(*v as u64),
            MetaValue::I64(v) if *v >= 0 => Some(*v as u64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            MetaValue::String(v) => Some(v),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TensorInfo {
    pub name: String,
    pub dims: Vec<u64>,
    /// ggml type id (0 F32, 1 F16, 2 Q4_0, ...).
    pub kind: u32,
    pub offset: u64,
}

impl TensorInfo {
    pub fn elements(&self) -> u64 {
        self.dims.iter().copied().product::<u64>().max(1)
    }
}

#[derive(Clone, Debug)]
pub struct Gguf {
    pub version: u32,
    pub metadata: BTreeMap<String, MetaValue>,
    pub tensors: Vec<TensorInfo>,
}

/// Human label for a ggml tensor type id.
pub fn quant_label(kind: u32) -> &'static str {
    match kind {
        0 => "F32",
        1 => "F16",
        2 => "Q4_0",
        3 => "Q4_1",
        6 => "Q5_0",
        7 => "Q5_1",
        8 => "Q8_0",
        9 => "Q8_1",
        10 => "Q2_K",
        11 => "Q3_K",
        12 => "Q4_K",
        13 => "Q5_K",
        14 => "Q6_K",
        15 => "Q8_K",
        16 => "IQ2_XXS",
        17 => "IQ2_XS",
        18 => "IQ3_XXS",
        19 => "IQ1_S",
        20 => "IQ4_NL",
        21 => "IQ3_S",
        22 => "IQ2_S",
        23 => "IQ4_XS",
        24 => "I8",
        25 => "I16",
        26 => "I32",
        27 => "I64",
        28 => "F64",
        29 => "IQ1_M",
        30 => "BF16",
        _ => "unknown",
    }
}

impl Gguf {
    pub fn read(path: &Path) -> Result<Self, GgufError> {
        let file = File::open(path)?;
        let mut reader = BufReader::with_capacity(1 << 20, file);
        Self::read_from(&mut reader)
    }

    pub fn read_from<R: Read>(reader: &mut R) -> Result<Self, GgufError> {
        let magic = read_u32(reader)?;
        if magic != GGUF_MAGIC {
            return Err(GgufError::BadMagic(magic));
        }
        let version = read_u32(reader)?;
        if !(1..=3).contains(&version) {
            return Err(GgufError::UnsupportedVersion(version));
        }
        let tensor_count = read_u64(reader)?;
        let metadata_count = read_u64(reader)?;
        if tensor_count > MAX_TENSORS || metadata_count > MAX_ARRAY {
            return Err(GgufError::TooLarge("tensor/metadata count"));
        }
        let mut metadata = BTreeMap::new();
        for _ in 0..metadata_count {
            let key = read_string(reader)?;
            let value = read_value(reader)?;
            metadata.insert(key, value);
        }
        let mut tensors = Vec::with_capacity(tensor_count.min(4096) as usize);
        for _ in 0..tensor_count {
            let name = read_string(reader)?;
            let n_dims = read_u32(reader)?;
            if n_dims > MAX_DIMS {
                return Err(GgufError::TooLarge("tensor dimensions"));
            }
            let mut dims = Vec::with_capacity(n_dims as usize);
            for _ in 0..n_dims {
                dims.push(read_u64(reader)?);
            }
            let kind = read_u32(reader)?;
            let offset = read_u64(reader)?;
            tensors.push(TensorInfo { name, dims, kind, offset });
        }
        Ok(Gguf { version, metadata, tensors })
    }

    pub fn architecture(&self) -> Option<&str> {
        self.metadata
            .get("general.architecture")
            .and_then(MetaValue::as_str)
    }

    pub fn name(&self) -> Option<&str> {
        self.metadata.get("general.name").and_then(MetaValue::as_str)
    }

    pub fn context_length(&self) -> Option<u64> {
        let arch = self.architecture()?;
        self.metadata
            .get(&format!("{arch}.context_length"))
            .and_then(MetaValue::as_u64)
    }

    pub fn parameter_count(&self) -> u64 {
        self.tensors.iter().map(TensorInfo::elements).sum()
    }

    /// The most common non-metadata tensor type, i.e. the quantization a user
    /// would name the file by.
    pub fn quant(&self) -> &'static str {
        let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
        for tensor in &self.tensors {
            if tensor.name.starts_with("token_embd")
                || tensor.name.starts_with("output")
                || tensor.name.starts_with("blk.")
            {
                *counts.entry(tensor.kind).or_default() += 1;
            }
        }
        counts
            .into_iter()
            .max_by_key(|(_, count)| *count)
            .map(|(kind, _)| quant_label(kind))
            .unwrap_or("unknown")
    }
}

fn read_exact<R: Read>(reader: &mut R, buffer: &mut [u8]) -> Result<(), GgufError> {
    reader.read_exact(buffer)?;
    Ok(())
}

fn read_u8<R: Read>(reader: &mut R) -> Result<u8, GgufError> {
    let mut b = [0u8; 1];
    read_exact(reader, &mut b)?;
    Ok(b[0])
}

fn read_u16<R: Read>(reader: &mut R) -> Result<u16, GgufError> {
    let mut b = [0u8; 2];
    read_exact(reader, &mut b)?;
    Ok(u16::from_le_bytes(b))
}

fn read_u32<R: Read>(reader: &mut R) -> Result<u32, GgufError> {
    let mut b = [0u8; 4];
    read_exact(reader, &mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64<R: Read>(reader: &mut R) -> Result<u64, GgufError> {
    let mut b = [0u8; 8];
    read_exact(reader, &mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_string<R: Read>(reader: &mut R) -> Result<String, GgufError> {
    let len = read_u64(reader)?;
    if len > MAX_STRING {
        return Err(GgufError::TooLarge("string"));
    }
    let mut bytes = vec![0u8; len as usize];
    read_exact(reader, &mut bytes)?;
    String::from_utf8(bytes).map_err(|_| GgufError::TooLarge("non-utf8 string"))
}

fn read_value<R: Read>(reader: &mut R) -> Result<MetaValue, GgufError> {
    let kind = read_u32(reader)?;
    match kind {
        0 => Ok(MetaValue::U8(read_u8(reader)?)),
        1 => Ok(MetaValue::I8(read_u8(reader)? as i8)),
        2 => Ok(MetaValue::U16(read_u16(reader)?)),
        3 => Ok(MetaValue::I16(read_u16(reader)? as i16)),
        4 => Ok(MetaValue::U32(read_u32(reader)?)),
        5 => Ok(MetaValue::I32(read_u32(reader)? as i32)),
        6 => Ok(MetaValue::F32(f32::from_bits(read_u32(reader)?))),
        7 => Ok(MetaValue::Bool(read_u8(reader)? != 0)),
        8 => Ok(MetaValue::String(read_string(reader)?)),
        9 => {
            let item_kind = read_u32(reader)?;
            let len = read_u64(reader)?;
            if len > MAX_ARRAY {
                return Err(GgufError::TooLarge("array"));
            }
            let per_item = 8u64.max(min_value_bytes(item_kind));
            if len.saturating_mul(per_item) > 64 * 1024 * 1024 {
                return Err(GgufError::TooLarge("array bytes"));
            }
            let mut items = Vec::with_capacity(len.min(4096) as usize);
            for _ in 0..len {
                items.push(read_typed(reader, item_kind)?);
            }
            Ok(MetaValue::Array(items))
        }
        10 => Ok(MetaValue::U64(read_u64(reader)?)),
        11 => Ok(MetaValue::I64(read_u64(reader)? as i64)),
        12 => Ok(MetaValue::F64(f64::from_bits(read_u64(reader)?))),
        other => Err(GgufError::BadType(other)),
    }
}

/// Read a value whose type was announced by an array header (the type tag is
/// not repeated per element).
fn read_typed<R: Read>(reader: &mut R, kind: u32) -> Result<MetaValue, GgufError> {
    match kind {
        0 => Ok(MetaValue::U8(read_u8(reader)?)),
        1 => Ok(MetaValue::I8(read_u8(reader)? as i8)),
        2 => Ok(MetaValue::U16(read_u16(reader)?)),
        3 => Ok(MetaValue::I16(read_u16(reader)? as i16)),
        4 => Ok(MetaValue::U32(read_u32(reader)?)),
        5 => Ok(MetaValue::I32(read_u32(reader)? as i32)),
        6 => Ok(MetaValue::F32(f32::from_bits(read_u32(reader)?))),
        7 => Ok(MetaValue::Bool(read_u8(reader)? != 0)),
        8 => Ok(MetaValue::String(read_string(reader)?)),
        9 => Err(GgufError::BadType(9)),
        10 => Ok(MetaValue::U64(read_u64(reader)?)),
        11 => Ok(MetaValue::I64(read_u64(reader)? as i64)),
        12 => Ok(MetaValue::F64(f64::from_bits(read_u64(reader)?))),
        other => Err(GgufError::BadType(other)),
    }
}

fn min_value_bytes(kind: u32) -> u64 {
    match kind {
        0 | 1 | 7 => 1,
        2 | 3 => 2,
        4 | 5 | 6 => 4,
        10 | 11 | 12 => 8,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_string(out: &mut Vec<u8>, value: &str) {
        out.extend_from_slice(&(value.len() as u64).to_le_bytes());
        out.extend_from_slice(value.as_bytes());
    }

    fn sample() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&GGUF_MAGIC.to_le_bytes());
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&2u64.to_le_bytes()); // tensors
        out.extend_from_slice(&4u64.to_le_bytes()); // metadata entries
        put_string(&mut out, "general.architecture");
        out.extend_from_slice(&8u32.to_le_bytes());
        put_string(&mut out, "llama");
        put_string(&mut out, "general.name");
        out.extend_from_slice(&8u32.to_le_bytes());
        put_string(&mut out, "unit-test");
        put_string(&mut out, "llama.context_length");
        out.extend_from_slice(&4u32.to_le_bytes());
        out.extend_from_slice(&4096u32.to_le_bytes());
        put_string(&mut out, "general.tags");
        out.extend_from_slice(&9u32.to_le_bytes()); // array
        out.extend_from_slice(&8u32.to_le_bytes()); // of strings
        out.extend_from_slice(&2u64.to_le_bytes());
        put_string(&mut out, "a");
        put_string(&mut out, "b");
        // Tensor 1: token_embd.weight [4096, 8] Q4_K
        put_string(&mut out, "token_embd.weight");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&4096u64.to_le_bytes());
        out.extend_from_slice(&8u64.to_le_bytes());
        out.extend_from_slice(&12u32.to_le_bytes());
        out.extend_from_slice(&0u64.to_le_bytes());
        // Tensor 2: blk.0.attn_q.weight [4096, 8] Q4_K
        put_string(&mut out, "blk.0.attn_q.weight");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&4096u64.to_le_bytes());
        out.extend_from_slice(&8u64.to_le_bytes());
        out.extend_from_slice(&12u32.to_le_bytes());
        out.extend_from_slice(&1024u64.to_le_bytes());
        out
    }

    #[test]
    fn reads_header_metadata_and_tensors() {
        let bytes = sample();
        let gguf = Gguf::read_from(&mut bytes.as_slice()).unwrap();
        assert_eq!(gguf.version, 3);
        assert_eq!(gguf.architecture(), Some("llama"));
        assert_eq!(gguf.context_length(), Some(4096));
        assert_eq!(gguf.tensors.len(), 2);
        assert_eq!(gguf.tensors[0].dims, vec![4096, 8]);
        assert_eq!(gguf.parameter_count(), 65_536);
        assert_eq!(gguf.quant(), "Q4_K");
    }

    #[test]
    fn rejects_bad_magic_and_absurd_counts() {
        let mut bytes = sample();
        bytes[0] = b'X';
        assert!(matches!(
            Gguf::read_from(&mut bytes.as_slice()),
            Err(GgufError::BadMagic(_))
        ));
        let mut huge = GGUF_MAGIC.to_le_bytes().to_vec();
        huge.extend_from_slice(&3u32.to_le_bytes());
        huge.extend_from_slice(&u64::MAX.to_le_bytes());
        huge.extend_from_slice(&0u64.to_le_bytes());
        assert!(matches!(
            Gguf::read_from(&mut huge.as_slice()),
            Err(GgufError::TooLarge(_))
        ));
    }

    #[test]
    fn truncation_is_an_error_not_a_panic() {
        let bytes = sample();
        for cut in [4, 8, 16, 40, bytes.len() - 1] {
            assert!(Gguf::read_from(&mut &bytes[..cut]).is_err());
        }
    }
}
