// Wrap — GPL-3.0-only.
//! Original copies of every package Wrap changes.
//!
//! Before the first change to a package, its original bytes are copied to
//! Wrap's data folder (never into the game) and their SHA-256 is recorded
//! in `manifest.json`. A restore checks that hash again before writing
//! anything back, then checks the restored file in the game too.

use crate::guard::GameDir;
use crate::{load_saved, now_ms, save_json, sha256_file, sha256_hex, write_atomic, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub sha256: String,
    pub size: u64,
    pub created_at: u64,
}

#[derive(Debug)]
pub struct BackupStore {
    dir: PathBuf,
    entries: BTreeMap<String, BackupEntry>,
}

/// Backup file names come from the game folder but are checked again, so a
/// bad name can never escape the backup folder either.
fn check_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '\0'])
        && name != ".."
        && name.to_ascii_lowercase().ends_with(".upk");
    if ok {
        Ok(())
    } else {
        Err(Error::OutsideGameDir(format!("invalid backup name {name:?}")))
    }
}

impl BackupStore {
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        let entries = load_saved(&dir.join("manifest.json")).unwrap_or_else(|| Self::rebuild(&dir));
        Ok(Self { dir, entries })
    }

    /// Without its list, a folder of backups still holds the originals.
    fn rebuild(dir: &Path) -> BTreeMap<String, BackupEntry> {
        let names = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
        names
            .filter(|n| check_name(n).is_ok())
            .filter_map(|n| {
                let path = dir.join(&n);
                let size = fs::metadata(&path).ok().map(|m| m.len()).filter(|&s| s > 0)?;
                Some((n, BackupEntry { sha256: sha256_file(&path).ok()?, size, created_at: now_ms() }))
            })
            .collect()
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn entry(&self, name: &str) -> Option<&BackupEntry> {
        self.entries.get(name)
    }

    pub fn names(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    fn save(&self) -> Result<()> {
        save_json(&self.dir.join("manifest.json"), &self.entries)
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        check_name(name)?;
        Ok(self.dir.join(name))
    }

    /// Backs up `name` from the game unless a valid backup already exists.
    /// An existing backup is never overwritten: it holds the true original.
    pub fn ensure(&mut self, game: &GameDir, name: &str) -> Result<BackupEntry> {
        if let Some(e) = self.entries.get(name) {
            self.verify(name, e)?;
            return Ok(e.clone());
        }
        let data = game.read_file(name)?;
        let entry = BackupEntry { sha256: sha256_hex(&data), size: data.len() as u64, created_at: now_ms() };
        let path = self.path(name)?;
        write_atomic(&path, &data)?;
        if sha256_file(&path)? != entry.sha256 {
            let _ = fs::remove_file(&path);
            return Err(Error::BackupCorrupt(format!("{name}: copy does not match the original")));
        }
        self.entries.insert(name.to_string(), entry.clone());
        self.save()?;
        Ok(entry)
    }

    fn verify(&self, name: &str, entry: &BackupEntry) -> Result<()> {
        if sha256_file(&self.path(name)?)? != entry.sha256 {
            return Err(Error::BackupCorrupt(name.to_string()));
        }
        Ok(())
    }

    /// Original bytes of `name`, checked against the recorded SHA-256.
    pub fn original(&self, name: &str) -> Result<Vec<u8>> {
        let entry = self.entries.get(name).ok_or_else(|| Error::msg(format!("no backup for {name}")))?;
        let data = fs::read(self.path(name)?)?;
        if sha256_hex(&data) != entry.sha256 {
            return Err(Error::BackupCorrupt(name.to_string()));
        }
        Ok(data)
    }

    /// Puts the original back into the game, verifies it, then drops the backup.
    pub fn restore(&mut self, game: &GameDir, name: &str) -> Result<()> {
        let data = self.original(name)?;
        game.write_file(name, &data, || Ok(()))?;
        drop(data);
        if game.hash_file(name)? != self.entries[name].sha256 {
            return Err(Error::msg(format!("{name}: restored file does not match its backup")));
        }
        self.forget(name)
    }

    /// Deletes a backup without touching the game.
    pub fn forget(&mut self, name: &str) -> Result<()> {
        let path = self.path(name)?;
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        self.entries.remove(name);
        self.save()
    }
}
