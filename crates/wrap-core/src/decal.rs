// Wrap — GPL-3.0-only.
//! Custom decals: the user's own pictures on a decal of the game.
//!
//! The format is the one custom decals are shared in (made for the
//! AlphaConsole plugin): a JSON file next to PNG pictures. It names the car
//! (`BodyID`), the game decal it is built on (`SkinID`), and which picture
//! goes to which texture parameter of that decal's material (`Body`).
//!
//! Each picture becomes a new texture of the decal's package, and the
//! material is pointed at it. No shared texture is changed.

use crate::official::Doc;
use crate::texture;
use crate::thumbs::Image;
use crate::upk::crypto::KeyRing;
use crate::upk::package::Package;
use crate::{write_atomic, Error, Result};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};

const MAX_FILE: u64 = 64 * 1024 * 1024;
/// Largest side of a texture written in a package.
const MAX_SIDE: u32 = 2048;
const MAX_PICTURES: usize = 8;

/// A decal read from its files.
#[derive(Clone)]
pub struct CustomDecal {
    pub name: String,
    pub body_id: i64,
    pub skin_id: i64,
    /// Texture parameter and the picture it takes.
    params: Vec<(String, usize)>,
    /// PNG files, each once.
    pngs: Vec<Vec<u8>>,
}

/// Decal files are written by hand: accept trailing commas and comments.
fn parse_loose(text: &str) -> Result<Value> {
    let (mut out, mut chars, mut in_string) = (String::new(), text.trim_start_matches('\u{feff}').chars().peekable(), false);
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_string = !in_string;
                out.push(c);
            }
            '\\' if in_string => {
                out.push(c);
                out.extend(chars.next());
            }
            '/' if !in_string && chars.peek() == Some(&'/') => {
                while chars.peek().is_some_and(|&c| c != '\n') {
                    chars.next();
                }
            }
            '}' | ']' if !in_string => {
                let kept = out.trim_end().trim_end_matches(',').len();
                out.truncate(kept);
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    serde_json::from_str(&out).map_err(|e| Error::msg(format!("Fichier de décal illisible : {e}")))
}

/// A picture named by the file, in its folder or below. Never outside.
fn inside(dir: &Path, name: &str) -> Result<PathBuf> {
    let path = PathBuf::from(name.replace('\\', "/"));
    if name.is_empty() || !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(Error::msg(format!("Image refusée, hors du dossier du décal : {name}")));
    }
    Ok(dir.join(path))
}

/// Names of the decals a file holds, in its order.
fn entries(json: &Value) -> Vec<(&String, &Value)> {
    json.as_object().map(|m| m.iter().filter(|(_, v)| v.get("Body").is_some_and(Value::is_object)).collect()).unwrap_or_default()
}

fn read(path: &Path) -> Result<Vec<u8>> {
    let meta = std::fs::metadata(path).map_err(|_| Error::msg(format!("Fichier manquant : {}", path.file_name().unwrap_or_default().to_string_lossy())))?;
    if meta.len() > MAX_FILE {
        return Err(Error::msg("Fichier trop gros pour un décal."));
    }
    Ok(std::fs::read(path)?)
}

impl CustomDecal {
    /// Reads decal number `which` of a JSON file, and the names of all of them.
    pub fn load(path: &Path, which: usize) -> Result<(Self, Vec<String>)> {
        let json = parse_loose(&String::from_utf8_lossy(&read(path)?))?;
        let list = entries(&json);
        let names = list.iter().map(|(n, _)| n.to_string()).collect();
        let (name, decal) = *list.get(which).ok_or_else(|| Error::msg("Ce fichier ne contient pas de décal (aucune partie « Body »)."))?;
        let id = |k: &str| decal.get(k).and_then(Value::as_i64).filter(|&i| i > 0);
        let body_id = id("BodyID").ok_or_else(|| Error::msg("Ce décal ne dit pas pour quelle voiture il est fait (BodyID)."))?;
        let skin_id = id("SkinID").ok_or_else(|| Error::msg("Ce décal ne dit pas sur quel décal du jeu il s'appuie (SkinID)."))?;
        let dir = path.parent().unwrap_or(Path::new("."));
        let (mut files, mut pngs, mut params) = (Vec::<PathBuf>::new(), Vec::new(), Vec::new());
        for (param, file) in decal["Body"].as_object().into_iter().flatten() {
            let Some(file) = file.as_str() else { continue };
            let file = inside(dir, file)?;
            let at = match files.iter().position(|f| *f == file) {
                Some(at) => at,
                None => {
                    if files.len() == MAX_PICTURES {
                        return Err(Error::msg("Trop d'images dans ce décal."));
                    }
                    pngs.push(read(&file)?);
                    files.push(file);
                    files.len() - 1
                }
            };
            params.push((param.clone(), at));
        }
        if params.is_empty() {
            return Err(Error::msg("Ce décal ne contient aucune image."));
        }
        let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
        Ok((Self { name, body_id, skin_id, params, pngs }, names))
    }

    /// Keeps a copy, to put the decal back after a game update.
    pub fn save(&self, dir: &Path) -> Result<()> {
        for (i, png) in self.pngs.iter().enumerate() {
            write_atomic(&dir.join(format!("{i}.png")), png)?;
        }
        let body: serde_json::Map<String, Value> = self.params.iter().map(|(p, i)| (p.clone(), json!(format!("{i}.png")))).collect();
        let mut root = serde_json::Map::new();
        root.insert(self.name.clone(), json!({ "BodyID": self.body_id, "SkinID": self.skin_id, "Body": body }));
        write_atomic(&dir.join("decal.json"), Value::Object(root).to_string().as_bytes())
    }

    /// The picture that shows best what the car will look like.
    pub fn picture(&self) -> Result<Image> {
        let wanted = ["1_Diffuse_Skin", "Skin", "Diffuse"];
        let i = wanted.iter().find_map(|w| self.params.iter().find(|(p, _)| p.eq_ignore_ascii_case(w))).unwrap_or(&self.params[0]).1;
        texture::read_png(&self.pngs[i])
    }

    /// Puts the pictures in the package of the decal `object`.
    pub fn apply(&self, file: &[u8], package: &str, object: &str, keys: &KeyRing) -> Result<Vec<u8>> {
        let mut doc = Doc::open(file, package, keys)?;
        let unknown = || Error::msg("Ce décal du jeu n'est pas fait comme les autres : Wrap ne sait pas y mettre tes images.");
        let count = doc.pkg.exports.len();
        let asset = (0..count)
            .find(|&i| doc.class(i) == "ProductAsset_Skin_TA" && doc.pkg.name(doc.pkg.exports[i].name).eq_ignore_ascii_case(object))
            .ok_or_else(unknown)?;
        let material = doc.get_ref(asset, "Skin").and_then(|r| usize::try_from(r).ok()).filter(|&r| r > 0 && r <= count).ok_or_else(unknown)? - 1;
        if doc.class(material) != "MaterialInstanceConstant" {
            return Err(unknown());
        }
        let model = (0..count).filter(|&i| doc.class(i) == "Texture2D").max_by_key(|&i| doc.data(i).len()).ok_or_else(unknown)?;
        let mut textures = Vec::new();
        for (i, png) in self.pngs.iter().enumerate() {
            let img = texture::read_png(png)?;
            let side = |v: u32| v.next_power_of_two().clamp(4, MAX_SIDE);
            let (w, h) = (side(img.width), side(img.height));
            let img = texture::fit(img, w, h);
            let (none, dxt5, name) = (doc.name("None"), doc.name("PF_DXT5"), doc.name(&format!("Wrap_Decal_{i}")));
            let data = texture::new_texture(&doc.names.names, doc.data(model), &img, none, dxt5).ok_or_else(unknown)?;
            let mut e = doc.pkg.exports[model].clone();
            e.name = [name, 0];
            e.data = data.into();
            doc.pkg.add_export(e);
            textures.push(doc.pkg.exports.len() as i32);
        }
        for (param, i) in &self.params {
            if !doc.set_texture_param(material, param, textures[*i]) {
                return Err(unknown());
            }
        }
        let out = doc.pkg.write().map_err(|e| Error::msg(e.to_string()))?;
        drop(doc);
        Package::open(&out, package, keys)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(json: &str) -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let png = crate::thumbs::encode_png(&Image { width: 4, height: 4, rgba: [9, 8, 7, 255].repeat(16) }).unwrap();
        std::fs::create_dir(tmp.path().join("img")).unwrap();
        std::fs::write(tmp.path().join("a.png"), &png).unwrap();
        std::fs::write(tmp.path().join("img/b.png"), &png).unwrap();
        let file = tmp.path().join("decal.json");
        std::fs::write(&file, json).unwrap();
        (tmp, file)
    }

    #[test]
    fn reads_a_decal_and_its_copy() {
        let (tmp, file) = folder(
            "\u{feff}{ // two decals\n \"Un\": {\"BodyID\": 23, \"SkinID\": 8945, \"Body\": {\"Diffuse\": \"a.png\", \"1_Diffuse_Skin\": \"a.png\", \"2_Mask\": \"img\\\\b.png\",},},\n \"Deux\": {\"BodyID\": 23, \"SkinID\": 1, \"Body\": {\"Skin\": \"a.png\"}} }",
        );
        let (d, names) = CustomDecal::load(&file, 0).unwrap();
        assert_eq!(names.len(), 2);
        let (d, d2) = if d.name == "Un" { (d, CustomDecal::load(&file, 1).unwrap().0) } else { (CustomDecal::load(&file, 1).unwrap().0, d) };
        assert_eq!((d.body_id, d.skin_id, d.params.len(), d.pngs.len()), (23, 8945, 3, 2));
        assert_eq!((d2.name.as_str(), d2.skin_id), ("Deux", 1));
        assert_eq!(d.picture().unwrap().width, 4);
        let copy = tmp.path().join("copy");
        d.save(&copy).unwrap();
        let back = CustomDecal::load(&copy.join("decal.json"), 0).unwrap().0;
        assert_eq!((back.name, back.skin_id, back.params.len(), back.pngs), (d.name, d.skin_id, 3, d.pngs));
    }

    #[test]
    fn refuses_other_files_and_other_folders() {
        for body in ["../a.png", "/etc/passwd", "C:\\a.png", "missing.png", ""] {
            let (_tmp, file) = folder(&json!({"X": {"BodyID": 23, "SkinID": 2, "Body": {"Skin": body}}}).to_string());
            assert!(CustomDecal::load(&file, 0).is_err(), "{body}");
        }
        for text in ["{}", "[]", "no", r#"{"X":{"Body":{"Skin":"a.png"}}}"#, r#"{"X":{"BodyID":23,"SkinID":2,"Body":{}}}"#] {
            let (_tmp, file) = folder(text);
            assert!(CustomDecal::load(&file, 0).is_err(), "{text}");
        }
    }
}
