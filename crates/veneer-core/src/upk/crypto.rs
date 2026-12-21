// Veneer — GPL-3.0-only.
// Adapted from VelocityRL `src-tauri/src/upk/crypto.rs`
// (c) bits / bitsfdb and contributors, GPL-3.0. See third_party/velocityrl.
//
// Package headers are encrypted with AES-256 in ECB mode. Each package uses
// one of a known set of keys; the right one is found by decrypting a probe
// block and checking that the compressed-chunk table it reveals is sane.

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use aes::Aes256;
use base64::Engine;
use std::collections::HashMap;

pub type Key = [u8; 32];

fn i32_le(buf: &[u8], off: usize) -> Option<i32> {
    buf.get(off..off + 4)?.try_into().ok().map(i32::from_le_bytes)
}

fn i64_le(buf: &[u8], off: usize) -> Option<i64> {
    buf.get(off..off + 8)?.try_into().ok().map(i64::from_le_bytes)
}

pub fn decrypt_ecb(key: &Key, data: &[u8]) -> Vec<u8> {
    let cipher = Aes256::new(GenericArray::from_slice(key));
    let mut buf = data.to_vec();
    for chunk in buf.chunks_exact_mut(16) {
        cipher.decrypt_block(GenericArray::from_mut_slice(chunk));
    }
    buf
}

/// Encrypts `data`, zero-padding it to a multiple of 16 bytes.
pub fn encrypt_ecb(key: &Key, data: &[u8]) -> Vec<u8> {
    let cipher = Aes256::new(GenericArray::from_slice(key));
    let mut buf = data.to_vec();
    buf.resize(buf.len().div_ceil(16) * 16, 0);
    for chunk in buf.chunks_exact_mut(16) {
        cipher.encrypt_block(GenericArray::from_mut_slice(chunk));
    }
    buf
}

fn decode_key(b64: &str) -> Option<Key> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
    bytes.try_into().ok()
}

/// All known keys, plus a package-name → key map for a fast first guess.
#[derive(Default, Clone)]
pub struct KeyRing {
    pub all: Vec<Key>,
    pub by_package: HashMap<String, Key>,
}

impl KeyRing {
    /// `keys_txt`: one base64 key per line. `keys_map_json`: `{ "package": "base64" }`.
    pub fn load(keys_txt: &str, keys_map_json: &str) -> Self {
        let all = keys_txt
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(decode_key)
            .collect();
        let raw: HashMap<String, String> = serde_json::from_str(keys_map_json).unwrap_or_default();
        let by_package = raw
            .into_iter()
            .filter_map(|(k, v)| Some((k.to_ascii_lowercase(), decode_key(&v)?)))
            .collect();
        Self { all, by_package }
    }

    pub fn for_package(&self, stem: &str) -> Option<Key> {
        let lower = stem.to_ascii_lowercase();
        let base = super::package_base(&lower).to_string();
        self.by_package.get(&lower).or_else(|| self.by_package.get(&base)).copied()
    }
}

fn probe<'a>(encrypted_block: &'a [u8], chunks_offset: i32) -> Option<(&'a [u8], usize)> {
    if chunks_offset < 0 {
        return None;
    }
    let start = (chunks_offset as usize) & !15;
    let block = encrypted_block.get(start..start + 32)?;
    Some((block, chunks_offset as usize % 16))
}

/// Strict check: the chunk table must point exactly at `depends_offset`.
pub fn find_valid_key(encrypted_block: &[u8], depends_offset: i32, chunks_offset: i32, keys: &[Key]) -> Option<Key> {
    let (block, inner) = probe(encrypted_block, chunks_offset)?;
    keys.iter().copied().find(|key| {
        let plain = decrypt_ecb(key, block);
        matches!(
            (i32_le(&plain, inner), i64_le(&plain, inner + 4)),
            (Some(count), Some(off)) if (1..=65_536).contains(&count) && off == depends_offset as i64
        )
    })
}

/// Looser check used when the key comes from the package map.
pub fn find_valid_key_relaxed(encrypted_block: &[u8], chunks_offset: i32, keys: &[Key]) -> Option<Key> {
    let (block, inner) = probe(encrypted_block, chunks_offset)?;
    keys.iter().copied().find(|key| {
        let plain = decrypt_ecb(key, block);
        matches!(i32_le(&plain, inner), Some(count) if (1..=256).contains(&count))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecb_roundtrip_pads_to_block() {
        let key = [7u8; 32];
        let data = b"hello veneer, seventeen+ bytes";
        let enc = encrypt_ecb(&key, data);
        assert_eq!(enc.len() % 16, 0);
        let dec = decrypt_ecb(&key, &enc);
        assert_eq!(&dec[..data.len()], data);
    }

    #[test]
    fn bundled_keys_parse() {
        let ring = KeyRing::load(crate::BUNDLED_KEYS, crate::BUNDLED_KEYS_MAP);
        assert!(ring.all.len() > 1000, "expected the bundled key list");
        assert!(!ring.by_package.is_empty());
    }
}
