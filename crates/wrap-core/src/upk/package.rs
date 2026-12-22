// Wrap — GPL-3.0-only.
// Adapted from VelocityRL `src-tauri/src/upk/package.rs` (read side only)
// (c) bits / bitsfdb and contributors, GPL-3.0. See third_party/velocityrl.
//
// Opens a cooked package for reading: decrypts the tables, inflates the zlib
// chunks, and exposes names, imports and each export's serialized data.
// File layout: [plain summary][names + imports + exports + chunk table,
// AES-encrypted][padding][zlib chunks].

use super::crypto::{self, KeyRing};
use super::{compression, file_stem, parser};
use crate::{Error, Result};
use std::ops::{Deref, Range};
use std::sync::Arc;

pub(super) const MAX_UNPACKED: usize = 256 * 1024 * 1024;

fn bad(msg: &str) -> Error {
    Error::msg(format!("package: {msg}"))
}

fn i32_at(d: &[u8], o: usize) -> Result<i32> {
    d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| bad("truncated"))
}

fn i64_at(d: &[u8], o: usize) -> Result<i64> {
    d.get(o..o + 8).map(|b| i64::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| bad("truncated"))
}

/// An object's bytes. All the objects of a package share the one copy of the
/// unpacked file; an object gets its own only once it is changed. The biggest
/// packages unpack to more than 100 MB: a second copy would show.
#[derive(Clone, Debug)]
pub enum Data {
    Shared(Arc<Vec<u8>>, Range<usize>),
    Own(Vec<u8>),
}

impl Data {
    /// `None` when the range is not in the file.
    pub(super) fn shared(file: &Arc<Vec<u8>>, range: Range<usize>) -> Option<Data> {
        file.get(range.clone())?;
        Some(Data::Shared(file.clone(), range))
    }

    pub fn to_mut(&mut self) -> &mut Vec<u8> {
        if let Data::Shared(..) = self {
            *self = Data::Own(self.to_vec());
        }
        match self {
            Data::Own(v) => v,
            Data::Shared(..) => unreachable!(),
        }
    }
}

impl Deref for Data {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Data::Shared(file, range) => &file[range.clone()],
            Data::Own(v) => v,
        }
    }
}

impl From<Vec<u8>> for Data {
    fn from(v: Vec<u8>) -> Data {
        Data::Own(v)
    }
}

impl Default for Data {
    fn default() -> Data {
        Data::Own(Vec::new())
    }
}

impl PartialEq for Data {
    fn eq(&self, other: &Data) -> bool {
        **self == **other
    }
}

#[derive(Debug, Clone)]
pub struct Import {
    pub class_name: i32,
    pub name: i32,
}

#[derive(Debug, Clone)]
pub struct Export {
    pub class: i32,
    pub name: i32,
    pub serial_offset: usize,
    pub data: Data,
}

pub struct Package {
    pub names: Vec<String>,
    pub imports: Vec<Import>,
    pub exports: Vec<Export>,
}

fn read_name(d: &[u8], o: usize) -> Result<(String, usize)> {
    let len = i32_at(d, o)?;
    let (text, end) = if len >= 0 {
        let n = len as usize;
        let b = d.get(o + 4..o + 4 + n).ok_or_else(|| bad("truncated name"))?;
        (String::from_utf8_lossy(b.strip_suffix(&[0]).unwrap_or(b)).into_owned(), o + 4 + n)
    } else {
        let n = (-(len as i64)) as usize;
        let b = d.get(o + 4..o + 4 + n * 2).ok_or_else(|| bad("truncated name"))?;
        let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
        (String::from_utf16_lossy(&units), o + 4 + n * 2)
    };
    Ok((text, end + 8))
}

impl Package {
    pub fn open(file: &[u8], package_name: &str, keys: &KeyRing) -> Result<Package> {
        let (summary, meta) = parser::parse_prefix(file).map_err(|e| bad(&e.to_string()))?;
        if summary.name_offset < 0 || summary.name_count < 0 || summary.import_count < 0 || summary.export_count < 0 {
            return Err(bad("negative table size"));
        }
        let no = summary.name_offset as usize;
        let enc_size = summary
            .total_header_size
            .checked_sub(meta.garbage_size)
            .and_then(|v| v.checked_sub(summary.name_offset))
            .filter(|v| *v > 0)
            .ok_or_else(|| bad("empty header"))? as usize;
        let enc_len = enc_size.div_ceil(16) * 16;
        let enc = file.get(no..no + enc_len).ok_or_else(|| bad("encrypted header out of range"))?;
        let mapped = keys.for_package(&file_stem(package_name));
        let key = mapped
            .and_then(|k| crypto::find_valid_key_relaxed(enc, meta.compressed_chunks_offset, &[k]))
            .or_else(|| crypto::find_valid_key(enc, summary.depends_offset, meta.compressed_chunks_offset, &keys.all))
            .or_else(|| crypto::find_valid_key_relaxed(enc, meta.compressed_chunks_offset, &keys.all))
            .ok_or_else(|| bad("no AES key for this package"))?;
        let plain = crypto::decrypt_ecb(&key, enc);
        let (_, chunks) = parser::parse_chunks_with_stride(&plain, meta.compressed_chunks_offset).map_err(|e| bad(&e.to_string()))?;

        let end = chunks.iter().map(|c| c.uncompressed_offset as usize + c.uncompressed_size as usize).max().unwrap_or(0);
        let size = end.max(no + plain.len());
        if size > MAX_UNPACKED {
            return Err(bad("too large"));
        }
        let mut data = vec![0u8; size];
        data[no..no + plain.len()].copy_from_slice(&plain);
        for c in &chunks {
            let start = c.compressed_offset as usize;
            let payload = file.get(start..start + c.compressed_size as usize).ok_or_else(|| bad("chunk out of range"))?;
            let raw = compression::decompress_chunk(payload).map_err(|e| bad(&e.to_string()))?;
            let at = c.uncompressed_offset as usize;
            data.get_mut(at..at + raw.len()).ok_or_else(|| bad("chunk past the end"))?.copy_from_slice(&raw);
        }

        let data = Arc::new(data);
        let mut o = no;
        // Counts come from the file: room for what the data can really hold.
        let room = |count: i32, entry: usize| (count as usize).min(data.len() / entry);
        let mut names = Vec::with_capacity(room(summary.name_count, 12));
        for _ in 0..summary.name_count {
            let (text, next) = read_name(&data, o)?;
            names.push(text);
            o = next;
        }
        if o != summary.import_offset as usize {
            return Err(bad("tables in an unexpected order"));
        }
        let mut imports = Vec::with_capacity(room(summary.import_count, 28));
        for _ in 0..summary.import_count {
            imports.push(Import { class_name: i32_at(&data, o + 8)?, name: i32_at(&data, o + 20)? });
            o += 28;
        }
        if o != summary.export_offset as usize {
            return Err(bad("tables in an unexpected order"));
        }
        let mut exports = Vec::with_capacity(room(summary.export_count, 72));
        for _ in 0..summary.export_count {
            let class = i32_at(&data, o)?;
            let name = i32_at(&data, o + 12)?;
            let size = i32_at(&data, o + 32)?.max(0) as usize;
            let off = i64_at(&data, o + 36)?.max(0) as usize;
            let net_count = i32_at(&data, o + 48)?;
            if !(0..=1 << 20).contains(&net_count) {
                return Err(bad("export table not recognized"));
            }
            o += 72 + 4 * net_count as usize;
            let body = Data::shared(&data, off..off.saturating_add(size)).ok_or_else(|| bad("export outside the package"))?;
            exports.push(Export { class, name, serial_offset: off, data: body });
        }
        Ok(Package { names, imports, exports })
    }

    pub fn name(&self, idx: i32) -> &str {
        self.names.get(idx.max(0) as usize).map(String::as_str).unwrap_or("")
    }

    /// Class name of an export ("Texture2D", ...), from its import entry.
    pub fn class_of(&self, e: &Export) -> &str {
        if e.class < 0 {
            self.imports.get((-e.class - 1) as usize).map(|i| self.name(i.name)).unwrap_or("")
        } else {
            ""
        }
    }
}
