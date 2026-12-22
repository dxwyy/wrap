// Wrap — GPL-3.0-only.
//! Edits bytes inside a package without changing any size, then writes it
//! back: the chunks are recompressed over the same ranges and only their
//! entries in the (encrypted) chunk table change. Names, imports, exports
//! and the summary stay byte for byte as they were.

use super::crypto::{self, KeyRing};
use super::{compression, file_stem, parser};
use crate::{Error, Result};

fn bad(msg: &str) -> Error {
    Error::msg(format!("package: {msg}"))
}

pub struct Unpacked {
    /// The package as the game sees it once inflated. Edit export data here.
    pub data: Vec<u8>,
    file: Vec<u8>,
    key: crypto::Key,
    plain: Vec<u8>,
    name_offset: usize,
    table_off: usize,
    stride: usize,
    chunks: Vec<parser::CompressedChunk>,
}

impl Unpacked {
    pub fn open(file: &[u8], package_name: &str, keys: &KeyRing) -> Result<Self> {
        let (s, m) = parser::parse_prefix(file).map_err(|e| bad(&e.to_string()))?;
        let no = usize::try_from(s.name_offset).map_err(|_| bad("negative name offset"))?;
        let enc_size = s
            .total_header_size
            .checked_sub(m.garbage_size)
            .and_then(|v| v.checked_sub(s.name_offset))
            .filter(|v| *v > 0)
            .ok_or_else(|| bad("empty header"))? as usize;
        let enc_len = enc_size.div_ceil(16) * 16;
        let enc = file.get(no..no + enc_len).ok_or_else(|| bad("encrypted header out of range"))?;
        let key = keys
            .for_package(&file_stem(package_name))
            .and_then(|k| crypto::find_valid_key_relaxed(enc, m.compressed_chunks_offset, &[k]))
            .or_else(|| crypto::find_valid_key(enc, s.depends_offset, m.compressed_chunks_offset, &keys.all))
            .or_else(|| crypto::find_valid_key_relaxed(enc, m.compressed_chunks_offset, &keys.all))
            .ok_or_else(|| bad("no AES key for this package"))?;
        let plain = crypto::decrypt_ecb(&key, enc);
        let (stride, chunks) = parser::parse_chunks_with_stride(&plain, m.compressed_chunks_offset).map_err(|e| bad(&e.to_string()))?;
        let end = chunks.iter().map(|c| c.uncompressed_offset as usize + c.uncompressed_size as usize).max().unwrap_or(0);
        let mut data = vec![0u8; end.max(no + plain.len())];
        data[no..no + plain.len()].copy_from_slice(&plain);
        for c in &chunks {
            let start = c.compressed_offset as usize;
            let payload = file.get(start..start + c.compressed_size as usize).ok_or_else(|| bad("chunk out of range"))?;
            let raw = compression::decompress_chunk(payload).map_err(|e| bad(&e.to_string()))?;
            if raw.len() != c.uncompressed_size as usize {
                return Err(bad("chunk size mismatch"));
            }
            let at = c.uncompressed_offset as usize;
            data.get_mut(at..at + raw.len()).ok_or_else(|| bad("chunk past the end"))?.copy_from_slice(&raw);
        }
        let first = chunks.iter().map(|c| c.compressed_offset as usize).min().unwrap_or(file.len());
        if first < no + enc_len || chunks.windows(2).any(|w| w[1].compressed_offset != w[0].compressed_offset + w[0].compressed_size as i64) {
            return Err(bad("chunks are not stored back to back"));
        }
        Ok(Unpacked { data, file: file.to_vec(), key, plain, name_offset: no, table_off: m.compressed_chunks_offset as usize, stride, chunks })
    }

    /// Rebuilds the file. Only the chunk payloads and their table entries
    /// differ from the original.
    pub fn to_file(&self) -> Result<Vec<u8>> {
        let first = self.chunks.iter().map(|c| c.compressed_offset as usize).min().unwrap_or(self.file.len());
        let mut plain = self.plain.clone();
        let mut packed = Vec::with_capacity(self.chunks.len());
        let mut at = first;
        for (k, c) in self.chunks.iter().enumerate() {
            let u = c.uncompressed_offset as usize;
            let raw = &self.data[u..u + c.uncompressed_size as usize];
            let z = compression::compress_chunk(&[raw]).map_err(|e| bad(&e.to_string()))?;
            let entry = self.table_off + 4 + k * self.stride;
            plain[entry + 12..entry + 20].copy_from_slice(&(at as i64).to_le_bytes());
            plain[entry + 20..entry + 24].copy_from_slice(&(z.len() as i32).to_le_bytes());
            at += z.len();
            packed.push(z);
        }
        let enc = crypto::encrypt_ecb(&self.key, &plain);
        let mut out = Vec::with_capacity(at);
        out.extend_from_slice(&self.file[..self.name_offset]);
        out.extend_from_slice(&enc);
        out.extend_from_slice(&self.file[self.name_offset + enc.len()..first]);
        for z in &packed {
            out.extend_from_slice(z);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::fake_texture_package;
    use crate::upk::package::Package;

    #[test]
    fn edit_and_write_back_keeps_everything_else() {
        let key = [9u8; 32];
        let ring = KeyRing { all: vec![key], ..Default::default() };
        let file = fake_texture_package("Tex", &key, 64, 64, 0xF800);
        let mut u = Unpacked::open(&file, "Tex_SF.upk", &ring).unwrap();
        let before = Package::open(&file, "Tex_SF.upk", &ring).unwrap();
        let off = before.exports[0].serial_offset + 30;
        u.data[off] ^= 0xFF;
        let out = u.to_file().unwrap();
        let after = Package::open(&out, "Tex_SF.upk", &ring).unwrap();
        assert_eq!(after.names, before.names);
        assert_eq!(after.exports.len(), before.exports.len());
        assert_eq!(after.exports[0].data[30], before.exports[0].data[30] ^ 0xFF);
        assert_eq!(&after.exports[0].data[..30], &before.exports[0].data[..30]);
        // Untouched: a second pass gives the same bytes.
        let again = Unpacked::open(&out, "Tex_SF.upk", &ring).unwrap().to_file().unwrap();
        assert_eq!(again, out);
    }
}
