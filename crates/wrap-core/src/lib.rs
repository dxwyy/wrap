// Wrap — GPL-3.0-only.
//! Wrap's core: everything that touches game files, with no UI and no
//! network code. The Tauri app is a thin layer over [`manager::Manager`].

pub mod backup;
pub mod decal;
pub mod detect;
pub mod guard;
pub mod manager;
pub mod mesh;
pub mod official;
pub mod official_table;
pub mod paint;
pub mod presets;
pub mod testkit;
pub mod texture;
pub mod thumbs;
pub mod title;
pub mod upk;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::path::Path;

/// Item list, derived from VelocityRL (see third_party/velocityrl).
pub const BUNDLED_ITEMS: &str = include_str!("../../../src-tauri/resources/items.json");
/// Package decryption keys, copied from VelocityRL (see third_party/velocityrl).
pub const BUNDLED_KEYS: &str = include_str!("../../../src-tauri/resources/keys.txt");
pub const BUNDLED_KEYS_MAP: &str = include_str!("../../../src-tauri/resources/keys_map.json");

#[derive(Debug)]
pub enum Error {
    Msg(String),
    Io(std::io::Error),
    /// A write would land outside the game's CookedPCConsole folder.
    OutsideGameDir(String),
    GameRunning,
    NoGameDir,
    /// A backup no longer matches the SHA-256 recorded when it was made.
    BackupCorrupt(String),
}

impl Error {
    pub fn msg(s: impl Into<String>) -> Self {
        Error::Msg(s.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Msg(m) => f.write_str(m),
            Error::Io(e) => write!(f, "erreur disque : {e}"),
            Error::OutsideGameDir(m) => write!(f, "écriture refusée hors du dossier du jeu : {m}"),
            Error::GameRunning => f.write_str("Le jeu est lancé. Ferme-le avant de modifier des fichiers."),
            Error::NoGameDir => f.write_str("Aucun dossier de jeu sélectionné."),
            Error::BackupCorrupt(m) => write!(f, "sauvegarde altérée, restauration annulée : {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Car bodies can be painted, never swapped.
pub const PAINT_ONLY: &str = "body";

/// The only categories Wrap swaps.
pub const COSMETIC_CATEGORIES: [&str; 9] = ["wheels", "boost", "goal_explosion", "trail", "antenna", "topper", "decal", "banner", "avatar_border"];

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Writes a file in Wrap's own data folder atomically.
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// One item of the catalogue. Field names match items.json.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct Item {
    #[serde(rename = "ID")]
    pub id: i64,
    pub product: String,
    pub slot: String,
    pub category: String,
    #[serde(default)]
    pub quality: Option<String>,
    #[serde(default)]
    pub paintable: Option<bool>,
    pub asset_package: String,
    #[serde(default)]
    pub asset_path: String,
    #[serde(default)]
    pub object_name: Option<String>,
    #[serde(default)]
    pub object_class: Option<String>,
    #[serde(default)]
    pub is_multi_asset_package: Option<bool>,
    #[serde(default)]
    pub compatible_body_id: Option<i64>,
    #[serde(default)]
    pub compatible_body_name: Option<String>,
}

impl Item {
    pub fn asset_ref(&self) -> upk::swap::AssetRef {
        upk::swap::AssetRef {
            asset_package: self.asset_package.clone(),
            asset_path: self.asset_path.clone(),
            object_name: self.object_name.clone(),
            is_multi_asset_package: self.is_multi_asset_package.unwrap_or(false),
        }
    }
}

pub fn load_items(json: &str) -> Result<Vec<Item>> {
    #[derive(Deserialize)]
    struct File {
        items: Vec<Item>,
    }
    let f: File = serde_json::from_str(json).map_err(|e| Error::msg(format!("items.json: {e}")))?;
    Ok(f.items.into_iter().filter(|i| i.category == PAINT_ONLY || COSMETIC_CATEGORIES.contains(&i.category.as_str())).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_items_load_with_categories() {
        let items = super::load_items(super::BUNDLED_ITEMS).unwrap();
        assert!(items.len() > 5000);
        for cat in super::COSMETIC_CATEGORIES {
            assert!(items.iter().any(|i| i.category == cat), "missing {cat}");
        }
        assert!(items.iter().filter(|i| i.category == super::PAINT_ONLY).all(|i| i.paintable == Some(true)), "cars are listed only to be painted");
    }
}
