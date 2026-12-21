// Wrap — GPL-3.0-only.
//! Unreal package (.upk) handling: header parsing, decryption, name renaming.

pub mod compression;
pub mod crypto;
pub mod edit;
pub mod nametable;
pub mod package;
pub mod parser;
pub mod props;
pub mod repack;
pub mod swap;

/// File stem of a package path or name: `Body_Octane_SF.upk` → `Body_Octane_SF`.
pub fn file_stem(path: &str) -> String {
    std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Package name without its `_SF` suffix.
pub fn package_base(stem: &str) -> &str {
    let lower = stem.to_ascii_lowercase();
    if lower.ends_with("_sf") {
        &stem[..stem.len() - 3]
    } else {
        stem
    }
}
