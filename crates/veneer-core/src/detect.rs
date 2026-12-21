// Veneer — GPL-3.0-only.
//! Finds the game install for Epic Games and Steam by reading the launchers'
//! own local files. Nothing is read outside these known locations.

use crate::guard::GameDir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Epic,
    Steam,
    Manual,
}

/// Steam folder name and Epic catalog name of the game.
const STEAM_DIR: &str = "rocketleague";
const EPIC_APP_NAMES: [&str; 1] = ["Sugar"];

/// Epic: `ProgramData/Epic/EpicGamesLauncher/Data/Manifests/*.item` are JSON
/// files with `AppName` / `DisplayName` and `InstallLocation`.
pub fn epic_candidates(program_data: &Path) -> Vec<PathBuf> {
    let dir = program_data.join("Epic").join("EpicGamesLauncher").join("Data").join("Manifests");
    let Ok(entries) = fs::read_dir(dir) else { return vec![] };
    let mut out = Vec::new();
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().map_or(true, |x| !x.eq_ignore_ascii_case("item")) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&p) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        let app = v.get("AppName").and_then(|x| x.as_str()).unwrap_or("");
        let display = v.get("DisplayName").and_then(|x| x.as_str()).unwrap_or("");
        let is_game = EPIC_APP_NAMES.contains(&app) || display.to_ascii_lowercase().replace(' ', "") == "rocketleague";
        if let (true, Some(loc)) = (is_game, v.get("InstallLocation").and_then(|x| x.as_str())) {
            out.push(PathBuf::from(loc));
        }
    }
    out
}

/// Steam: every library listed in `steamapps/libraryfolders.vdf`.
pub fn steam_candidates(steam_roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = steam_roots.to_vec();
    for root in steam_roots {
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(vdf) {
            libs.extend(vdf_paths(&text));
        }
    }
    libs.into_iter().map(|l| l.join("steamapps").join("common").join(STEAM_DIR)).collect()
}

/// Pulls the `"path"  "D:\\Games\\Steam"` values out of libraryfolders.vdf.
pub fn vdf_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|l| {
            let parts: Vec<&str> = l.split('"').collect();
            (parts.len() >= 4 && parts[1].eq_ignore_ascii_case("path")).then(|| PathBuf::from(parts[3].replace("\\\\", "\\")))
        })
        .collect()
}

/// Default places to look on this machine.
pub fn system_locations() -> (PathBuf, Vec<PathBuf>) {
    let env = |k: &str, d: &str| std::env::var_os(k).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(d));
    let program_data = env("ProgramData", r"C:\ProgramData");
    let steam = vec![
        env("ProgramFiles(x86)", r"C:\Program Files (x86)").join("Steam"),
        env("ProgramFiles", r"C:\Program Files").join("Steam"),
    ];
    (program_data, steam)
}

/// First valid install, Epic first, then Steam.
pub fn detect_in(program_data: &Path, steam_roots: &[PathBuf]) -> Option<(GameDir, Source)> {
    let epic = epic_candidates(program_data).into_iter().map(|p| (p, Source::Epic));
    let steam = steam_candidates(steam_roots).into_iter().map(|p| (p, Source::Steam));
    epic.chain(steam).find_map(|(p, s)| GameDir::open(p).ok().map(|g| (g, s)))
}

pub fn detect() -> Option<(GameDir, Source)> {
    let (pd, steam) = system_locations();
    detect_in(&pd, &steam)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_game(root: &Path) {
        let c = root.join("TAGame/CookedPCConsole");
        fs::create_dir_all(&c).unwrap();
        for m in crate::guard::MARKERS {
            fs::write(c.join(m), b"x").unwrap();
        }
    }

    #[test]
    fn finds_epic_install_from_manifest() {
        let t = tempfile::tempdir().unwrap();
        let game = t.path().join("Games/rocketleague");
        make_game(&game);
        let man = t.path().join("PD/Epic/EpicGamesLauncher/Data/Manifests");
        fs::create_dir_all(&man).unwrap();
        fs::write(man.join("other.item"), r#"{"AppName":"Fortnite","InstallLocation":"C:/nope"}"#).unwrap();
        let json = serde_json::json!({"AppName": "Sugar", "DisplayName": "Rocket League", "InstallLocation": game});
        fs::write(man.join("abc.item"), json.to_string()).unwrap();
        let (gd, src) = detect_in(&t.path().join("PD"), &[]).unwrap();
        assert_eq!(src, Source::Epic);
        assert!(gd.root().ends_with("CookedPCConsole"));
    }

    #[test]
    fn finds_steam_install_in_extra_library() {
        let t = tempfile::tempdir().unwrap();
        let steam = t.path().join("Steam");
        let lib = t.path().join("Lib2");
        make_game(&lib.join("steamapps/common/rocketleague"));
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        let vdf = format!("\"libraryfolders\"\n{{\n \"1\"\n {{\n  \"path\"\t\t\"{}\"\n }}\n}}\n", lib.display().to_string().replace('\\', "\\\\"));
        fs::write(steam.join("steamapps/libraryfolders.vdf"), vdf).unwrap();
        let (_, src) = detect_in(&t.path().join("none"), &[steam]).unwrap();
        assert_eq!(src, Source::Steam);
    }

    #[test]
    fn nothing_found_is_none() {
        let t = tempfile::tempdir().unwrap();
        assert!(detect_in(t.path(), &[t.path().to_path_buf()]).is_none());
    }
}
