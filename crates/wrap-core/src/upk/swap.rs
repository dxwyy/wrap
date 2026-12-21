// Wrap — GPL-3.0-only.
// Adapted from VelocityRL `src-tauri/src/upk/legacy_swapper.rs`
// (c) bits / bitsfdb and contributors, GPL-3.0. See third_party/velocityrl.
//
// A swap takes the package of the item you want to see (the "donor"),
// decrypts its header, renames its objects to the names of the item you own,
// re-encrypts it with the owned package's key and returns the bytes. The game
// then loads the donor's content when it asks for your item. Pure function:
// no file is read or written here.

use super::crypto::{self, KeyRing};
use super::{file_stem, nametable, package_base, parser};
use crate::{Error, Result};

const MAX_NAME_COUNT: i32 = 50_000;
const IMPORT_ENTRY_SIZE: usize = 28;

/// The fields of an item that matter for naming.
#[derive(Debug, Clone)]
pub struct AssetRef {
    pub asset_package: String,
    pub asset_path: String,
    pub object_name: Option<String>,
    pub is_multi_asset_package: bool,
}

fn to_pascal_case(s: &str) -> String {
    s.split('_')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join("_")
}

fn add_pair(pairs: &mut Vec<(String, String)>, old: String, new: String) {
    if !old.is_empty() && !new.is_empty() && old != new && !pairs.contains(&(old.clone(), new.clone())) {
        pairs.push((old, new));
    }
}

fn object_name(a: &AssetRef) -> String {
    if let Some(obj) = a.object_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return obj.to_string();
    }
    if let Some(last) = a.asset_path.split('.').map(str::trim).filter(|s| !s.is_empty()).last() {
        return last.to_string();
    }
    package_base(&file_stem(&a.asset_package)).to_string()
}

/// Which names of the donor package must be renamed, and to what, so the game
/// finds the donor's objects under the owned item's names.
pub fn infer_name_pairs(owned: &AssetRef, donor: &AssetRef) -> Vec<(String, String)> {
    let donor_stem = file_stem(&donor.asset_package);
    let owned_stem = file_stem(&owned.asset_package);
    let donor_base = package_base(&donor_stem);
    let owned_base = package_base(&owned_stem);
    let d = object_name(donor);
    let t = object_name(owned);
    let mut pairs = Vec::new();
    let p = &mut pairs;

    if !donor_base.is_empty() && donor_base.eq_ignore_ascii_case(owned_base) {
        // Both items live in the same package: park the owned object, then
        // give the donor object its name.
        if !d.eq_ignore_ascii_case(&t) {
            for (a, b) in [("", ""), ("", "_TA"), ("", "_archetype")] {
                add_pair(p, format!("{a}{t}{b}"), format!("{a}{t}_Orig{b}"));
            }
            add_pair(p, format!("MIC_{t}"), format!("MIC_{t}_Orig"));
            add_pair(p, d.clone(), t.clone());
            add_pair(p, format!("{d}_TA"), format!("{t}_TA"));
            add_pair(p, format!("{d}_archetype"), format!("{t}_archetype"));
            add_pair(p, format!("MIC_{d}"), format!("MIC_{t}"));
        }
        return pairs;
    }

    for (pre, post) in [("", ""), ("", "_TA"), ("", "_archetype"), ("MIC_", ""), ("MIC_WHEEL_", ""), ("FXActor_", ""), ("FXActor_Explosion_", ""), ("Explosion_", "")] {
        add_pair(p, format!("{pre}{d}{post}"), format!("{pre}{t}{post}"));
    }
    let (dp, tp) = (to_pascal_case(&d), to_pascal_case(&t));
    for (pre, post) in [("", ""), ("", "_TA"), ("", "_archetype"), ("MIC_", ""), ("FXActor_", ""), ("Explosion_", "")] {
        add_pair(p, format!("{pre}{dp}{post}"), format!("{pre}{tp}{post}"));
    }

    if !donor_base.is_empty() && !owned_base.is_empty() {
        let (dbp, tbp) = (to_pascal_case(donor_base), to_pascal_case(owned_base));
        let donor_multi = donor.is_multi_asset_package || !d.eq_ignore_ascii_case(donor_base);
        if donor_multi {
            // Move the package's default object aside so it is not picked up
            // when the game looks for the owned object.
            if !donor_base.eq_ignore_ascii_case(&d) {
                add_pair(p, donor_base.to_string(), format!("{donor_base}_Sibling"));
                add_pair(p, dbp.clone(), format!("{dbp}_Sibling"));
                add_pair(p, format!("MIC_{donor_base}"), format!("MIC_{donor_base}_Sibling"));
            }
        } else {
            add_pair(p, donor_base.to_string(), owned_base.to_string());
            add_pair(p, donor_base.to_string(), tbp.clone());
            add_pair(p, dbp.clone(), owned_base.to_string());
            add_pair(p, dbp.clone(), tbp.clone());
            for src in [donor_base, dbp.as_str()] {
                add_pair(p, format!("{src}_TA"), format!("{tbp}_TA"));
                add_pair(p, format!("{src}_archetype"), format!("{tbp}_archetype"));
            }
            for (src, dst) in [(donor_base, owned_base), (dbp.as_str(), tbp.as_str())] {
                for pre in ["MIC_", "MIC_WHEEL_", "FXActor_", "FXActor_Explosion_", "Explosion_", "Archetypes."] {
                    add_pair(p, format!("{pre}{src}"), format!("{pre}{dst}"));
                }
            }
        }
        for (src, dst) in [(donor_base, owned_base), (dbp.as_str(), tbp.as_str())] {
            for post in ["_SF", "_sf", "_Thumbnail", "_SM"] {
                add_pair(p, format!("{src}{post}"), format!("{dst}{post}"));
            }
        }
    }
    pairs
}

fn rel(abs: i32, base: i32, label: &str) -> Result<usize> {
    let d = abs.checked_sub(base).ok_or_else(|| Error::msg(format!("{label}: offset overflow")))?;
    usize::try_from(d).map_err(|_| Error::msg(format!("{label} ({abs}) is before the name table ({base})")))
}

fn patch_i32(data: &mut [u8], off: usize, v: i32) {
    if let Some(s) = data.get_mut(off..off + 4) {
        s.copy_from_slice(&v.to_le_bytes());
    }
}

fn i32_at(b: &[u8], off: usize) -> i32 {
    b.get(off..off + 4).and_then(|s| s.try_into().ok()).map(i32::from_le_bytes).unwrap_or(0)
}

fn names_in_block(header: &[u8], name_count: i32) -> Vec<String> {
    let mut c = std::io::Cursor::new(header);
    let mut out = Vec::new();
    for _ in 0..name_count.clamp(0, MAX_NAME_COUNT) {
        let Ok(name) = parser::read_fstring(&mut c) else { break };
        c.set_position(c.position() + 8);
        out.push(name);
    }
    out
}

/// Location of the encrypted header block inside a package file.
struct EncBlock {
    start: usize,
    aligned_len: usize,
}

fn enc_block(file: &[u8], s: &parser::FileSummary, m: &parser::CompressionMeta) -> Result<EncBlock> {
    if s.name_offset < 0 || s.name_count < 0 || s.name_count > MAX_NAME_COUNT {
        return Err(Error::msg("implausible name table in package header"));
    }
    let size = s
        .total_header_size
        .checked_sub(m.garbage_size)
        .and_then(|v| v.checked_sub(s.name_offset))
        .filter(|v| *v > 0)
        .ok_or_else(|| Error::msg("encrypted header block is empty"))? as usize;
    let start = s.name_offset as usize;
    let aligned_len = size.div_ceil(16) * 16;
    if start.checked_add(aligned_len).map_or(true, |end| end > file.len()) {
        return Err(Error::msg("encrypted header block runs past the end of the file"));
    }
    Ok(EncBlock { start, aligned_len })
}

fn key_for(file: &[u8], package: &str, keys: &KeyRing) -> Result<crypto::Key> {
    let (s, m) = parser::parse_prefix(file).map_err(|e| Error::msg(format!("{package}: {e}")))?;
    let b = enc_block(file, &s, &m)?;
    let enc = &file[b.start..b.start + b.aligned_len];
    keys.for_package(&file_stem(package))
        .and_then(|k| crypto::find_valid_key_relaxed(enc, m.compressed_chunks_offset, &[k]))
        .or_else(|| crypto::find_valid_key(enc, s.depends_offset, m.compressed_chunks_offset, &keys.all))
        .or_else(|| crypto::find_valid_key_relaxed(enc, m.compressed_chunks_offset, &keys.all))
        .ok_or_else(|| Error::msg(format!("no decryption key for {package}")))
}

/// Points the swapped package at the installed Engine package GUID, so the
/// game does not reject it as built for another version.
fn patch_engine_guid(header: &mut [u8], s: &parser::FileSummary, header_delta: i32, guid: [u8; 16]) {
    let names = names_in_block(header, s.name_count);
    let name = |i: i32| names.get(i.max(0) as usize).map(String::as_str).unwrap_or("");
    let import_rel = (s.import_offset - s.name_offset) as usize;
    let mut engine_idx = Vec::new();
    for i in 0..s.import_count.max(0) as usize {
        let off = import_rel + i * IMPORT_ENTRY_SIZE;
        if off + IMPORT_ENTRY_SIZE > header.len() {
            break;
        }
        if name(i32_at(header, off + 8)).eq_ignore_ascii_case("Package") && name(i32_at(header, off + 20)).eq_ignore_ascii_case("Engine") {
            engine_idx.push(-(i as i32 + 1));
        }
    }
    if s.import_export_guids_offset >= 0 && s.import_guids_count > 0 && !engine_idx.is_empty() {
        let start = (s.import_export_guids_offset as i64 - s.name_offset as i64 + header_delta as i64) as usize;
        for i in 0..s.import_guids_count as usize {
            let off = start + i * 20;
            if off + 20 > header.len() {
                break;
            }
            if engine_idx.contains(&i32_at(header, off)) {
                header[off + 4..off + 20].copy_from_slice(&guid);
            }
        }
    }
}

/// Builds the bytes that replace the owned item's package.
///
/// * `donor`: original bytes of the package of the item to show.
/// * `owned`: original bytes of the owned item's package (only its key is used).
/// * `engine_guid`: GUID of the installed Engine.upk, when known.
pub fn build_swapped_package(
    donor: &[u8],
    donor_package: &str,
    owned: &[u8],
    owned_package: &str,
    pairs: &[(String, String)],
    keys: &KeyRing,
    engine_guid: Option<[u8; 16]>,
) -> Result<Vec<u8>> {
    if pairs.is_empty() {
        return Err(Error::msg("these two items already share the same asset names"));
    }
    let (ds, dm) = parser::parse_prefix(donor).map_err(|e| Error::msg(format!("{donor_package}: {e}")))?;
    let block = enc_block(donor, &ds, &dm)?;
    let donor_key = key_for(donor, donor_package, keys)?;
    let plain = crypto::decrypt_ecb(&donor_key, &donor[block.start..block.start + block.aligned_len]);

    let import_off = rel(ds.import_offset, ds.name_offset, "import_offset")?;
    let export_off = rel(ds.export_offset, ds.name_offset, "export_offset")?;
    let depends_off = rel(ds.depends_offset, ds.name_offset, "depends_offset")?;
    if import_off > export_off || export_off > depends_off || depends_off > plain.len() {
        return Err(Error::msg("package header tables are out of order"));
    }

    let (mut header, header_delta) =
        nametable::apply_header_renames(plain, import_off, export_off, depends_off, ds.depends_offset, ds.name_count, pairs)
            .map_err(Error::msg)?;
    let header_delta = i32::try_from(header_delta).map_err(|_| Error::msg("header size change too large"))?;

    // Refuse to write a package that still carries only the donor's names:
    // the game would not find the owned item and could crash.
    let owned_stem = file_stem(owned_package);
    let owned_base = package_base(&owned_stem).to_string();
    let donor_stem = file_stem(donor_package);
    if !package_base(&donor_stem).eq_ignore_ascii_case(&owned_base) {
        let names = names_in_block(&header, ds.name_count);
        let pascal = to_pascal_case(&owned_base);
        let found = names.iter().any(|n| n.eq_ignore_ascii_case(&owned_stem) || n.eq_ignore_ascii_case(&owned_base) || n.eq_ignore_ascii_case(&pascal));
        if !found {
            return Err(Error::msg(format!("could not remap '{donor_stem}' to '{owned_stem}'; swap aborted so the game does not crash")));
        }
    }

    // The game decrypts the file with the key it expects for the owned package.
    let out_key = key_for(owned, owned_package, keys)?;

    let new_len = header.len().div_ceil(16) * 16;
    let new_len = new_len.max(block.aligned_len);
    let growth = new_len as i64 - block.aligned_len as i64;
    if growth.max(header_delta as i64) > dm.garbage_size as i64 {
        return Err(Error::msg(format!("header grew by {growth} bytes but only {} bytes of padding are free", dm.garbage_size)));
    }
    if let Some(guid) = engine_guid {
        patch_engine_guid(&mut header, &ds, header_delta, guid);
    }
    header.resize(new_len, 0);
    let enc = crypto::encrypt_ecb(&out_key, &header);

    let mut out = donor.to_vec();
    let old_end = block.start + block.aligned_len;
    out.splice(block.start..old_end, enc);
    let gap = block.start + new_len;
    if growth > 0 {
        let trim = growth as usize;
        if gap + trim > out.len() {
            return Err(Error::msg("not enough padding to absorb the header growth"));
        }
        out.drain(gap..gap + trim);
    }

    // The data stays where it was in the file: what the tables gain, the
    // padding loses, and the total header size does not change.
    if header_delta != 0 {
        let o = parser::find_summary_offsets(&out).map_err(|e| Error::msg(e.to_string()))?;
        patch_i32(&mut out, o.import_offset_offset, ds.import_offset + header_delta);
        patch_i32(&mut out, o.export_offset_offset, ds.export_offset + header_delta);
        patch_i32(&mut out, o.depends_offset_offset, ds.depends_offset + header_delta);
        if ds.import_export_guids_offset > 0 {
            patch_i32(&mut out, o.import_export_guids_offset_offset, ds.import_export_guids_offset + header_delta);
        }
        patch_i32(&mut out, dm.meta_file_offset, dm.garbage_size - header_delta);
        patch_i32(&mut out, dm.meta_file_offset + 4, dm.compressed_chunks_offset + header_delta);
    }
    Ok(out)
}

/// GUID of a package (used for Engine.upk).
pub fn package_guid(file: &[u8]) -> Option<[u8; 16]> {
    parser::parse_prefix(file).ok().map(|(s, _)| s.guid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(pkg: &str, obj: &str) -> AssetRef {
        AssetRef { asset_package: pkg.into(), asset_path: format!("{pkg}.{obj}"), object_name: Some(obj.into()), is_multi_asset_package: false }
    }

    #[test]
    fn pairs_map_donor_names_to_owned_names() {
        let pairs = infer_name_pairs(&asset("Body_Octane", "Body_Octane"), &asset("Body_Fennec", "Body_Fennec"));
        assert!(pairs.contains(&("Body_Fennec".into(), "Body_Octane".into())));
        assert!(pairs.contains(&("Body_Fennec_SF".into(), "Body_Octane_SF".into())));
        assert!(pairs.iter().all(|(a, b)| a != b));
    }

    #[test]
    fn same_package_parks_the_owned_object() {
        let pairs = infer_name_pairs(&asset("Skin_Octane", "Skin_Octane_Flames"), &asset("Skin_Octane", "Skin_Octane_Stars"));
        assert_eq!(pairs[0], ("Skin_Octane_Flames".into(), "Skin_Octane_Flames_Orig".into()));
        assert!(pairs.contains(&("Skin_Octane_Stars".into(), "Skin_Octane_Flames".into())));
    }

    /// Longer or shorter names move the tables; every other name and the
    /// item's data must come out exactly as they went in.
    #[test]
    fn only_the_paired_names_change() {
        use crate::upk::package::Package;
        let key = [7u8; 32];
        let keys = KeyRing { all: vec![key], ..Default::default() };
        let donor = crate::testkit::fake_texture_package("Skin_bartees", &key, 8, 8, 0xF800);
        let before = Package::open(&donor, "Skin_bartees_SF.upk", &keys).unwrap();
        for new in ["Skin_Galacticgate_and_more", "Skin_a"] {
            let owned = crate::testkit::fake_package(&["None"], &key, b"body");
            let pairs = [("Skin_bartees".to_string(), new.to_string())];
            let out = build_swapped_package(&donor, "Skin_bartees_SF.upk", &owned, &format!("{new}_SF.upk"), &pairs, &keys, None).unwrap();
            let after = Package::open(&out, "x_SF.upk", &keys).unwrap();
            let want: Vec<String> = before.names.iter().map(|n| if n == "Skin_bartees" { new.into() } else { n.clone() }).collect();
            assert_eq!(after.names, want);
            assert_eq!(after.exports[0].data, before.exports[0].data);
            assert_eq!(out.len(), donor.len());
        }
    }
}
