// Veneer — GPL-3.0-only.
//! Named sets of swaps, saved locally and shareable as JSON.

use crate::{now_ms, write_atomic, Error, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const FORMAT: &str = "veneer-preset";
const MAX_NAME: usize = 60;
const MAX_SWAPS: usize = 500;
const MAX_IMPORT_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PresetSwap {
    pub owned_id: i64,
    pub target_id: i64,
    #[serde(default)]
    pub paint: Option<crate::paint::Paint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub created_at: u64,
    pub swaps: Vec<PresetSwap>,
}

pub struct PresetStore {
    path: PathBuf,
    list: Vec<Preset>,
}

fn clean_name(name: &str) -> Result<String> {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
    if n.is_empty() {
        return Err(Error::msg("Le preset doit avoir un nom."));
    }
    Ok(n)
}

impl PresetStore {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let list = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| Error::msg(format!("presets.json: {e}")))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e.into()),
        };
        Ok(Self { path, list })
    }

    pub fn list(&self) -> &[Preset] {
        &self.list
    }

    pub fn get(&self, id: &str) -> Option<&Preset> {
        self.list.iter().find(|p| p.id == id)
    }

    fn save(&self) -> Result<()> {
        let json = serde_json::to_vec_pretty(&self.list).map_err(|e| Error::msg(e.to_string()))?;
        write_atomic(&self.path, &json)
    }

    pub fn add(&mut self, name: &str, swaps: Vec<PresetSwap>) -> Result<Preset> {
        if swaps.len() > MAX_SWAPS {
            return Err(Error::msg("Trop de swaps dans ce preset."));
        }
        let created_at = now_ms();
        let mut id = format!("p{created_at}");
        while self.get(&id).is_some() {
            id.push('x');
        }
        let p = Preset { id, name: clean_name(name)?, created_at, swaps };
        self.list.insert(0, p.clone());
        self.save()?;
        Ok(p)
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        self.list.retain(|p| p.id != id);
        self.save()
    }
}

/// Shared file format. Item names are informative; IDs are what count.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportFile {
    format: String,
    version: u32,
    name: String,
    swaps: Vec<ExportSwap>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportSwap {
    owned_id: i64,
    #[serde(default)]
    owned: Option<String>,
    target_id: i64,
    #[serde(default)]
    target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paint: Option<crate::paint::Paint>,
}

pub fn to_export(p: &Preset, name_of: impl Fn(i64) -> Option<String>) -> Result<String> {
    let f = ExportFile {
        format: FORMAT.into(),
        version: 1,
        name: p.name.clone(),
        swaps: p.swaps.iter().map(|s| ExportSwap { owned_id: s.owned_id, owned: name_of(s.owned_id), target_id: s.target_id, target: name_of(s.target_id), paint: s.paint.clone() }).collect(),
    };
    serde_json::to_string_pretty(&f).map_err(|e| Error::msg(e.to_string()))
}

pub struct Imported {
    pub name: String,
    pub swaps: Vec<PresetSwap>,
}

pub fn parse_export(json: &str) -> Result<Imported> {
    if json.len() > MAX_IMPORT_BYTES {
        return Err(Error::msg("Fichier trop gros pour être un preset."));
    }
    let f: ExportFile = serde_json::from_str(json).map_err(|e| Error::msg(format!("Ce fichier n'est pas un preset Veneer valide : {e}")))?;
    if f.format != FORMAT || f.version != 1 {
        return Err(Error::msg("Ce fichier n'est pas un preset Veneer (format ou version inconnus)."));
    }
    if f.swaps.len() > MAX_SWAPS {
        return Err(Error::msg("Trop de swaps dans ce preset."));
    }
    Ok(Imported { name: clean_name(&f.name)?, swaps: f.swaps.into_iter().map(|s| PresetSwap { owned_id: s.owned_id, target_id: s.target_id, paint: s.paint }).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_then_import_roundtrip() {
        let p = Preset { id: "p1".into(), name: "Nuit".into(), created_at: 1, swaps: vec![PresetSwap { owned_id: 23, target_id: 4284, paint: Some(crate::paint::Paint { name: "Pink".into(), rgb: [242, 108, 180] }) }] };
        let json = to_export(&p, |i| Some(format!("item{i}"))).unwrap();
        let back = parse_export(&json).unwrap();
        assert_eq!(back.name, "Nuit");
        assert_eq!(back.swaps, p.swaps);
    }

    #[test]
    fn rejects_foreign_or_huge_files() {
        assert!(parse_export(r#"{"format":"other","version":1,"name":"x","swaps":[]}"#).is_err());
        assert!(parse_export("not json").is_err());
        assert!(parse_export(&"x".repeat(MAX_IMPORT_BYTES + 1)).is_err());
        assert!(parse_export(r#"{"format":"veneer-preset","version":1,"name":"   ","swaps":[]}"#).is_err());
    }
}
