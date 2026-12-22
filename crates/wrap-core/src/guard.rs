// Wrap — GPL-3.0-only.
//! The only code allowed to write into the game.
//!
//! A [`GameDir`] is a canonical path to a `CookedPCConsole` folder. Every
//! write goes through [`GameDir::write_file`], which accepts a bare `.upk`
//! file name only: no separators, no `..`, no absolute path, no symlink, and
//! the final path must resolve inside the folder. Anything else is refused
//! before a single byte is written.

use crate::{Error, Result};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameDir {
    root: PathBuf,
}

/// End of the name of a file being written.
const TMP: &str = ".wrap-tmp.upk";

/// Marker files that a real `CookedPCConsole` folder contains.
pub const MARKERS: [&str; 2] = ["TAGame.upk", "Engine.upk"];

impl GameDir {
    /// Opens a `CookedPCConsole` folder. Accepts the game root or the
    /// `TAGame` folder too, and walks down to `TAGame/CookedPCConsole`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let candidates = [path.to_path_buf(), path.join("CookedPCConsole"), path.join("TAGame").join("CookedPCConsole")];
        for c in candidates {
            if MARKERS.iter().all(|m| c.join(m).is_file()) {
                let root = fs::canonicalize(&c)?;
                if root.file_name().map_or(true, |n| !n.eq_ignore_ascii_case("CookedPCConsole")) {
                    continue;
                }
                return Ok(Self { root });
            }
        }
        Err(Error::msg(format!("Ce dossier n'est pas celui du jeu (TAGame/CookedPCConsole avec TAGame.upk) : {}", path.display())))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Validates a bare package file name and returns its full path.
    pub fn resolve(&self, name: &str) -> Result<PathBuf> {
        let refuse = |why: &str| Err(Error::OutsideGameDir(format!("{name:?}: {why}")));
        if name.is_empty() || name.len() > 200 {
            return refuse("empty or too long");
        }
        if name.contains(['/', '\\', ':', '\0']) {
            return refuse("must be a file name, not a path");
        }
        let p = Path::new(name);
        let mut comps = p.components();
        if !matches!((comps.next(), comps.next()), (Some(Component::Normal(_)), None)) {
            return refuse("must be a single file name");
        }
        if !name.to_ascii_lowercase().ends_with(".upk") || name.starts_with('.') {
            return refuse("only .upk packages can be changed");
        }
        let full = self.root.join(name);
        // A symlink could point anywhere: refuse it.
        if let Ok(meta) = fs::symlink_metadata(&full) {
            if meta.file_type().is_symlink() {
                return refuse("symbolic links are not allowed");
            }
            if !meta.is_file() {
                return refuse("not a regular file");
            }
        }
        // Belt and braces: the parent must be the canonical root itself.
        let parent = full.parent().map(fs::canonicalize).transpose()?;
        if parent.as_deref() != Some(self.root.as_path()) {
            return refuse("resolves outside the game folder");
        }
        Ok(full)
    }

    /// Finds an existing package by name, ignoring case and an optional
    /// `_SF` suffix or `.upk` extension. Returns the real file name.
    pub fn find_package(&self, package: &str) -> Option<String> {
        let stem = crate::upk::file_stem(package);
        let stem = if stem.is_empty() { package.trim().to_string() } else { stem };
        let base = crate::upk::package_base(&stem).to_ascii_lowercase();
        let wanted = [format!("{}.upk", stem.to_ascii_lowercase()), format!("{base}_sf.upk"), format!("{base}.upk")];
        let entries = fs::read_dir(&self.root).ok()?;
        let mut names: Vec<String> = entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
        names.sort();
        wanted.iter().find_map(|w| names.iter().find(|n| n.to_ascii_lowercase() == *w).cloned())
    }

    pub fn read_file(&self, name: &str) -> Result<Vec<u8>> {
        let path = self.resolve(name)?;
        let len = fs::metadata(&path)?.len();
        if len > 512 * 1024 * 1024 {
            return Err(Error::msg(format!("{name} is too large to handle safely")));
        }
        Ok(fs::read(path)?)
    }

    pub fn hash_file(&self, name: &str) -> Result<String> {
        Ok(crate::sha256_file(&self.resolve(name)?)?)
    }

    /// Replaces a package atomically: write a temp file next to it, flush,
    /// then rename over the original. The temp name is also checked. `ready`
    /// runs just before the rename; the game is left as it is when it fails.
    pub fn write_file(&self, name: &str, data: &[u8], ready: impl FnOnce() -> Result<()>) -> Result<()> {
        let path = self.resolve(name)?;
        let tmp_name = format!("{name}{TMP}");
        let tmp = self.resolve(&tmp_name)?;
        let res = (|| -> Result<()> {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(data)?;
            f.sync_all()?;
            drop(f);
            ready()?;
            Ok(fs::rename(&tmp, &path)?)
        })();
        if let Err(e) = res {
            let _ = fs::remove_file(&tmp);
            // 32 = sharing violation, 5 = access denied: the game holds the file.
            if matches!(&e, Error::Io(e) if matches!(e.raw_os_error(), Some(32) | Some(5))) {
                return Err(Error::msg(format!("{name} est utilisé par le jeu en ce moment. Retourne au menu principal ou ferme le jeu, puis réessaie.")));
            }
            return Err(e);
        }
        Ok(())
    }

    /// Whether the folder still answers: its drive may have been unplugged.
    pub fn present(&self) -> bool {
        MARKERS.iter().all(|m| self.root.join(m).is_file())
    }

    /// Removes what a write cut short (power cut, Wrap killed) left behind.
    pub fn remove_leftovers(&self) {
        for e in fs::read_dir(&self.root).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().ends_with(TMP) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn fake_game() -> (tempfile::TempDir, GameDir) {
        let tmp = tempfile::tempdir().unwrap();
        let cooked = tmp.path().join("rocketleague/TAGame/CookedPCConsole");
        fs::create_dir_all(&cooked).unwrap();
        for m in MARKERS {
            fs::write(cooked.join(m), b"marker").unwrap();
        }
        let gd = GameDir::open(tmp.path().join("rocketleague")).unwrap();
        (tmp, gd)
    }

    #[test]
    fn opens_from_game_root_or_cooked_folder() {
        let (tmp, gd) = fake_game();
        let direct = GameDir::open(tmp.path().join("rocketleague/TAGame/CookedPCConsole")).unwrap();
        assert_eq!(gd, direct);
        assert!(GameDir::open(tmp.path()).is_err());
    }

    #[test]
    fn finds_packages_ignoring_case_and_sf_suffix() {
        let (_t, gd) = fake_game();
        fs::write(gd.root().join("Body_Octane_SF.upk"), b"x").unwrap();
        assert_eq!(gd.find_package("body_octane").as_deref(), Some("Body_Octane_SF.upk"));
        assert_eq!(gd.find_package("Body_Octane_SF.upk").as_deref(), Some("Body_Octane_SF.upk"));
        assert_eq!(gd.find_package("Body_Missing"), None);
    }
}
