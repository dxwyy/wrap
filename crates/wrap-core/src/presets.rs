// Wrap — GPL-3.0-only.
//! Named sets of swaps, saved locally and shareable as JSON or as a code to
//! paste in a message.

use crate::{now_ms, write_atomic, Error, Result};
use base64::engine::{general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::PathBuf;

pub const FORMAT: &str = "wrap-preset";
/// Start of a code: the exported JSON without item names, zlib, base64.
const CODE: &str = "WRAP-";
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owned: Option<String>,
    target_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paint: Option<crate::paint::Paint>,
}

fn export_file(p: &Preset, name_of: impl Fn(i64) -> Option<String>) -> ExportFile {
    ExportFile {
        format: FORMAT.into(),
        version: 1,
        name: p.name.clone(),
        swaps: p.swaps.iter().map(|s| ExportSwap { owned_id: s.owned_id, owned: name_of(s.owned_id), target_id: s.target_id, target: name_of(s.target_id), paint: s.paint.clone() }).collect(),
    }
}

pub fn to_export(p: &Preset, name_of: impl Fn(i64) -> Option<String>) -> Result<String> {
    serde_json::to_string_pretty(&export_file(p, name_of)).map_err(|e| Error::msg(e.to_string()))
}

pub fn to_code(p: &Preset) -> Result<String> {
    let json = serde_json::to_vec(&export_file(p, |_| None)).map_err(|e| Error::msg(e.to_string()))?;
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&json)?;
    Ok(format!("{CODE}{}", URL_SAFE_NO_PAD.encode(z.finish()?)))
}

fn from_code(code: &str) -> Result<String> {
    let bad = || Error::msg("Ce code n'est pas valide. Copie-le en entier, de WRAP- jusqu'à la fin.");
    // Messages may cut a long code into lines.
    let text: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let z = URL_SAFE_NO_PAD.decode(text).map_err(|_| bad())?;
    let mut json = String::new();
    flate2::read::ZlibDecoder::new(&z[..]).take(MAX_IMPORT_BYTES as u64 + 1).read_to_string(&mut json).map_err(|_| bad())?;
    Ok(json)
}

pub struct Imported {
    pub name: String,
    pub swaps: Vec<PresetSwap>,
}

/// Reads a preset from its JSON or its code.
pub fn parse_export(text: &str) -> Result<Imported> {
    let from_code = text.trim().strip_prefix(CODE).filter(|_| text.len() <= MAX_IMPORT_BYTES).map(from_code).transpose()?;
    let json = from_code.as_deref().unwrap_or(text);
    if json.len() > MAX_IMPORT_BYTES {
        return Err(Error::msg("Fichier trop gros pour être un preset."));
    }
    let f: ExportFile = serde_json::from_str(json).map_err(|e| Error::msg(format!("Ce fichier n'est pas un preset Wrap valide : {e}")))?;
    if f.format != FORMAT || f.version != 1 {
        return Err(Error::msg("Ce fichier n'est pas un preset Wrap (format ou version inconnus)."));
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
    fn code_roundtrip_survives_a_message() {
        let paint = |n: &str| Some(crate::paint::Paint { name: n.into(), rgb: [1, 2, 3] });
        let swaps: Vec<PresetSwap> = (0..12).map(|i| PresetSwap { owned_id: 20 + i, target_id: 4000 + i * 7, paint: paint("Cobalt").filter(|_| i % 2 == 0) }).collect();
        let p = Preset { id: "p1".into(), name: "Été à deux".into(), created_at: 1, swaps };
        let code = to_code(&p).unwrap();
        assert!(code.starts_with("WRAP-") && code.len() < 400, "{} {code}", code.len());
        let back = parse_export(&format!("  {}\n{} ", &code[..60], &code[60..])).unwrap();
        assert_eq!((back.name, back.swaps), (p.name, p.swaps));
        for cut in ["WRAP-", "WRAP-abc", &code[..code.len() / 2]] {
            assert!(parse_export(cut).is_err());
        }
    }

    #[test]
    fn a_code_cannot_unpack_without_limit() {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(&vec![b' '; 50 * MAX_IMPORT_BYTES]).unwrap();
        assert!(parse_export(&format!("{CODE}{}", URL_SAFE_NO_PAD.encode(z.finish().unwrap()))).is_err());
    }

    #[test]
    fn rejects_foreign_or_huge_files() {
        assert!(parse_export(r#"{"format":"other","version":1,"name":"x","swaps":[]}"#).is_err());
        assert!(parse_export("not json").is_err());
        assert!(parse_export(&"x".repeat(MAX_IMPORT_BYTES + 1)).is_err());
        assert!(parse_export(r#"{"format":"wrap-preset","version":1,"name":"   ","swaps":[]}"#).is_err());
    }
}
