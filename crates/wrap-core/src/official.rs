// Wrap — GPL-3.0-only.
//! Paints an item the way the game does.
//!
//! Nearly every paintable item ships its painted look in its own package: a
//! painted material next to the normal one, or a painted particle system.
//! A `ProductAttribute_PaintSettings_TA` object says which material to use,
//! which parameter receives the colour, which variant of the paint to take,
//! and what changes for special cases such as Black. The game follows those
//! rules when a painted item is shown. This module follows the same rules
//! once, inside the package, so the unpainted item shows its painted look.

use crate::official_table::{OfficialPaint, OFFICIAL_PAINTS};
use crate::upk::crypto::KeyRing;
use crate::upk::edit::EditPackage;
use crate::upk::swap::AssetRef;
use crate::upk::file_stem;
use crate::upk::package::Package;
use crate::upk::props::{self, Prop};
use crate::{Error, Result};

type Rgb = [f32; 3];

/// What to paint with: one of the game's paints, or any colour.
#[derive(Debug, Clone, Copy)]
pub enum Source {
    Official(&'static OfficialPaint),
    Custom([u8; 3]),
}

const VARIANTS: [&str; 9] =
    ["Primary", "LightAccent", "DarkAccent", "Emissive", "DeEmissive", "Complementary", "Balanced", "Tertiary", "Additive"];

pub fn by_name(name: &str) -> Option<&'static OfficialPaint> {
    OFFICIAL_PAINTS.iter().find(|p| p.name.eq_ignore_ascii_case(name))
}

fn variant_index(name: &str) -> usize {
    let short = name.strip_prefix("PaintColorVariant_").unwrap_or(name);
    VARIANTS.iter().position(|v| *v == short).unwrap_or(match short {
        "Unused3" => 9,
        "Unused4" => 10,
        "Unused5" => 11,
        _ => 0,
    })
}

impl Source {
    fn color(&self, variant: &str) -> Rgb {
        let i = variant_index(variant);
        match self {
            // Slots a paint leaves empty are black, as in the game.
            Source::Official(p) => p.colors[i],
            Source::Custom(rgb) => {
                let c = rgb.map(|v| (v as f32 / 255.0).powf(2.2));
                match VARIANTS.get(i).copied().unwrap_or("Primary") {
                    "LightAccent" => c.map(|v| v + (1.0 - v) * 0.3),
                    "DarkAccent" | "DeEmissive" => c.map(|v| v * 0.55),
                    "Emissive" => c.map(|v| v * 1.8),
                    _ => c,
                }
            }
        }
    }

    fn object(&self) -> &str {
        match self {
            Source::Official(p) => p.object,
            Source::Custom(_) => "",
        }
    }
}

fn i32_at(d: &[u8], o: usize) -> i32 {
    d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap())).unwrap_or(0)
}
fn f32_at(d: &[u8], o: usize) -> f32 {
    f32::from_bits(i32_at(d, o) as u32)
}
fn put_i32(d: &mut [u8], o: usize, v: i32) {
    d[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_rgb(d: &mut [u8], o: usize, c: Rgb) {
    for (k, v) in c.iter().enumerate() {
        d[o + 4 * k..o + 4 * k + 4].copy_from_slice(&v.to_le_bytes());
    }
}

/// Package being edited, with helpers to read and write tagged properties.
pub(crate) struct Doc {
    pub(crate) pkg: EditPackage,
    pub(crate) names: Package,
}

impl Doc {
    pub(crate) fn open(file: &[u8], package: &str, keys: &KeyRing) -> Result<Self> {
        let first = keys.for_package(&file_stem(package));
        let pkg = first
            .and_then(|k| EditPackage::open(file, &[k]).ok())
            .map(Ok)
            .unwrap_or_else(|| EditPackage::open(file, &keys.all))
            .map_err(|e| Error::msg(format!("{package}: {e}")))?;
        let mut d = Doc { names: Package { names: vec![], imports: vec![], exports: vec![] }, pkg };
        d.sync_names();
        Ok(d)
    }

    fn sync_names(&mut self) {
        self.names.names = self.pkg.names.iter().map(|n| n.text.clone()).collect();
    }

    pub(crate) fn name(&mut self, text: &str) -> i32 {
        let before = self.pkg.names.len();
        let i = self.pkg.name_index(text);
        if self.pkg.names.len() != before {
            self.sync_names();
        }
        i
    }

    pub(crate) fn class(&self, i: usize) -> String {
        self.pkg.object_name(self.pkg.exports[i].class)
    }

    fn props(&self, i: usize) -> Vec<Prop> {
        props::read(&self.names, &self.pkg.exports[i].data).unwrap_or_default()
    }

    pub(crate) fn data(&self, i: usize) -> &[u8] {
        &self.pkg.exports[i].data
    }

    fn data_mut(&mut self, i: usize) -> &mut Vec<u8> {
        self.pkg.exports[i].data.to_mut()
    }

    fn find(&self, i: usize, path: &str) -> Option<Prop> {
        self.props(i).into_iter().find(|p| p.path == path)
    }

    /// The object a property points to.
    pub(crate) fn get_ref(&self, i: usize, path: &str) -> Option<i32> {
        self.find(i, path).filter(|p| p.size == 4).map(|p| i32_at(self.data(i), p.at))
    }

    fn get_name(&self, i: usize, path: &str) -> Option<String> {
        self.find(i, path).map(|p| self.names.name(i32_at(self.data(i), p.at)).to_string())
    }

    fn get_bool(&self, i: usize, path: &str) -> bool {
        self.find(i, path).is_some_and(|p| self.data(i)[p.at] != 0)
    }

    /// References held by an array of objects.
    fn refs(&self, i: usize, p: &Prop) -> Vec<i32> {
        let d = self.data(i);
        let n = i32_at(d, p.at).max(0) as usize;
        if p.size != 4 + 4 * n {
            return vec![];
        }
        (0..n).map(|k| i32_at(d, p.at + 4 + 4 * k)).collect()
    }

    fn get_refs(&self, i: usize, path: &str) -> Vec<i32> {
        self.find(i, path).map(|p| self.refs(i, &p)).unwrap_or_default()
    }

    /// Index of a material instance exported by this package.
    fn mic(&self, r: i32) -> Option<usize> {
        let i = usize::try_from(r).ok()?.checked_sub(1)?;
        (i < self.pkg.exports.len() && self.class(i).starts_with("MaterialInstance")).then_some(i)
    }

    fn is_material(&self, r: i32) -> bool {
        if r > 0 {
            (r as usize) <= self.pkg.exports.len() && self.class(r as usize - 1).starts_with("Material") && !self.class(r as usize - 1).starts_with("MaterialE")
        } else if r < 0 {
            let k = (-r) as usize - 1;
            self.pkg.imports.get(k).is_some_and(|m| {
                let c = self.pkg.name(m.class_name);
                c == "Material" || c.starts_with("MaterialInstance")
            })
        } else {
            false
        }
    }

    fn tag(&mut self, out: &mut Vec<u8>, name: &str, ty: &str, size: usize, inner: Option<&str>) {
        for v in [self.name(name), 0, self.name(ty), 0, size as i32, 0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        if let Some(s) = inner {
            for v in [self.name(s), 0] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }

    /// One element of VectorParameterValues / ScalarParameterValues.
    fn param_element(&mut self, param: &str, value: &[f32]) -> Vec<u8> {
        let mut e = Vec::new();
        self.tag(&mut e, "ParameterName", "NameProperty", 8, None);
        for v in [self.name(param), 0] {
            e.extend_from_slice(&v.to_le_bytes());
        }
        if value.len() == 1 {
            self.tag(&mut e, "ParameterValue", "FloatProperty", 4, None);
        } else {
            self.tag(&mut e, "ParameterValue", "StructProperty", 16, Some("LinearColor"));
        }
        for v in value {
            e.extend_from_slice(&v.to_le_bytes());
        }
        self.tag(&mut e, "ExpressionGUID", "StructProperty", 16, Some("Guid"));
        e.extend_from_slice(&[0u8; 16]);
        for v in [self.name("None"), 0] {
            e.extend_from_slice(&v.to_le_bytes());
        }
        e
    }

    /// Sets a parameter of a material instance, adding it when missing.
    fn set_material_param(&mut self, i: usize, param: &str, value: &[f32]) -> bool {
        let list = if value.len() == 1 { "ScalarParameterValues" } else { "VectorParameterValues" };
        let props = self.props(i);
        for p in props.iter().filter(|p| p.path.starts_with(list) && p.name == "ParameterName") {
            if !self.names.name(i32_at(self.data(i), p.at)).eq_ignore_ascii_case(param) {
                continue;
            }
            let path = p.path.replace(".ParameterName", ".ParameterValue");
            let Some(v) = props.iter().find(|q| q.path == path) else { continue };
            if v.size != 4 * value.len() {
                continue;
            }
            for (k, x) in value.iter().enumerate() {
                put_i32(self.data_mut(i), v.at + 4 * k, x.to_bits() as i32);
            }
            return true;
        }
        let element = self.param_element(param, value);
        if let Some(a) = props.iter().find(|p| p.path == list && p.inner == "structs") {
            let (at, size) = (a.at, a.size);
            let n = i32_at(self.data(i), at);
            let grown = (size + element.len()) as i32;
            let d = self.data_mut(i);
            put_i32(d, at, n + 1);
            put_i32(d, at - 8, grown);
            d.splice(at + size..at + size, element);
            return true;
        }
        if props.iter().any(|p| p.path == list) {
            return false; // present but not understood: leave it alone
        }
        let Some((start, _, _)) = props::bounds(&self.names, self.data(i)) else { return false };
        let mut new = Vec::new();
        self.tag(&mut new, list, "ArrayProperty", 4 + element.len(), None);
        new.extend_from_slice(&1i32.to_le_bytes());
        new.extend(element);
        self.data_mut(i).splice(start..start, new);
        true
    }

    /// Points a texture parameter of a material instance at `texture`,
    /// adding the parameter when the instance does not set it yet.
    pub(crate) fn set_texture_param(&mut self, i: usize, param: &str, texture: i32) -> bool {
        const LIST: &str = "TextureParameterValues";
        let props = self.props(i);
        for p in props.iter().filter(|p| p.path.starts_with(LIST) && p.name == "ParameterName") {
            if self.names.name(i32_at(self.data(i), p.at)).eq_ignore_ascii_case(param) {
                let path = p.path.replace(".ParameterName", ".ParameterValue");
                let Some(at) = props.iter().find(|q| q.path == path && q.size == 4).map(|q| q.at) else { return false };
                put_i32(self.data_mut(i), at, texture);
                return true;
            }
        }
        let Some((at, size)) = props.iter().find(|p| p.path == LIST && p.inner == "structs").map(|a| (a.at, a.size)) else { return false };
        let mut e = Vec::new();
        self.tag(&mut e, "ParameterName", "NameProperty", 8, None);
        for v in [self.name(param), 0] {
            e.extend_from_slice(&v.to_le_bytes());
        }
        self.tag(&mut e, "ParameterValue", "ObjectProperty", 4, None);
        e.extend_from_slice(&texture.to_le_bytes());
        self.tag(&mut e, "ExpressionGUID", "StructProperty", 16, Some("Guid"));
        e.extend_from_slice(&[0u8; 16]);
        for v in [self.name("None"), 0] {
            e.extend_from_slice(&v.to_le_bytes());
        }
        let n = i32_at(self.data(i), at);
        let d = self.data_mut(i);
        put_i32(d, at, n + 1);
        put_i32(d, at - 8, (size + e.len()) as i32);
        d.splice(at + size..at + size, e);
        true
    }

    /// Adds a colour to the parameters a car body puts on whatever decal it
    /// wears, so the paint shows with and without a decal.
    fn set_skin_param(&mut self, asset: usize, param: &str, c: Rgb) {
        const LIST: &str = "SkinParameters.VectorParameters";
        let props = self.props(asset);
        for p in props.iter().filter(|p| p.path.starts_with(LIST) && p.name == "Name") {
            if self.names.name(i32_at(self.data(asset), p.at)).eq_ignore_ascii_case(param) {
                let path = format!("{}Value", p.path.trim_end_matches("Name"));
                if let Some(v) = props.iter().find(|q| q.path == path) {
                    put_rgb(self.data_mut(asset), v.at, c);
                    return;
                }
            }
        }
        let mut e = Vec::new();
        self.tag(&mut e, "Name", "NameProperty", 8, None);
        for v in [self.name(param), 0] {
            e.extend_from_slice(&v.to_le_bytes());
        }
        self.tag(&mut e, "Value", "StructProperty", 16, Some("LinearColor"));
        for v in [c[0], c[1], c[2], 1.0] {
            e.extend_from_slice(&v.to_le_bytes());
        }
        for v in [self.name("None"), 0] {
            e.extend_from_slice(&v.to_le_bytes());
        }
        // A struct's size sits 16 bytes before its value, an array's 8.
        let outer = props.iter().find(|p| p.path == "SkinParameters").map(|p| (p.at, p.size));
        let array = props.iter().find(|p| p.path == LIST).map(|p| (p.at, p.size));
        match (outer, array) {
            (Some((oat, osize)), Some((at, size))) => {
                let n = i32_at(self.data(asset), at);
                let grow = e.len();
                let d = self.data_mut(asset);
                put_i32(d, at, n + 1);
                put_i32(d, at - 8, (size + grow) as i32);
                put_i32(d, oat - 16, (osize + grow) as i32);
                d.splice(at + size..at + size, e);
            }
            _ => {
                let mut list = Vec::new();
                self.tag(&mut list, "VectorParameters", "ArrayProperty", 4 + e.len(), None);
                list.extend_from_slice(&1i32.to_le_bytes());
                list.extend(e);
                if let Some((oat, osize)) = outer {
                    let d = self.data_mut(asset);
                    put_i32(d, oat - 16, (osize + list.len()) as i32);
                    d.splice(oat..oat, list);
                } else if let Some((start, _, _)) = props::bounds(&self.names, self.data(asset)) {
                    for v in [self.name("None"), 0] {
                        list.extend_from_slice(&v.to_le_bytes());
                    }
                    let mut new = Vec::new();
                    self.tag(&mut new, "SkinParameters", "StructProperty", list.len(), Some("MaterialParams"));
                    new.extend(list);
                    self.data_mut(asset).splice(start..start, new);
                }
            }
        }
    }

    /// Where a skeletal mesh keeps its material references.
    fn skeletal_slots(&self, mesh: usize) -> Vec<usize> {
        let Some((_, end, _)) = props::bounds(&self.names, self.data(mesh)) else { return vec![] };
        let d = self.data(mesh);
        for p in (end..(end + 64).min(d.len().saturating_sub(8))).step_by(4) {
            let count = i32_at(d, p);
            if (1..=32).contains(&count) && (0..count as usize).all(|k| self.is_material(i32_at(d, p + 4 + 4 * k))) {
                return (0..count as usize).map(|k| p + 4 + 4 * k).collect();
            }
        }
        vec![]
    }

    /// New material instance on top of `parent`, a material from another
    /// package that cannot be edited here. Returns its reference.
    fn child_material(&mut self, parent: i32) -> Option<i32> {
        let model = (0..self.pkg.exports.len()).find(|&i| self.class(i) == "MaterialInstanceConstant")?;
        let mut data = (-1i32).to_le_bytes().to_vec();
        self.tag(&mut data, "Parent", "ObjectProperty", 4, None);
        data.extend_from_slice(&parent.to_le_bytes());
        for v in [self.name("None"), 0] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        let name = self.name(&format!("{}_Wrap", self.pkg.object_name(parent)));
        let mut e = self.pkg.exports[model].clone();
        e.name = [name, 0];
        e.data = data.into();
        self.pkg.add_export(e);
        Some(self.pkg.exports.len() as i32)
    }

    /// Gives every material of a car body the paint. Returns how many.
    fn paint_body(&mut self, asset: usize, param: &str, c: Rgb) -> usize {
        self.set_skin_param(asset, param, c);
        let mesh = self.find(asset, "Mesh").map(|p| i32_at(self.data(asset), p.at)).unwrap_or(0);
        let mut n = 1;
        let Some(mesh) = usize::try_from(mesh).ok().and_then(|m| m.checked_sub(1)).filter(|m| *m < self.pkg.exports.len()) else { return n };
        for at in self.skeletal_slots(mesh) {
            let mut r = i32_at(self.data(mesh), at);
            if self.mic(r).is_none() {
                let Some(child) = self.child_material(r) else { continue };
                put_i32(self.data_mut(mesh), at, child);
                r = child;
            }
            if let Some(i) = self.mic(r) {
                n += self.set_material_param(i, param, &[c[0], c[1], c[2], 1.0]) as usize;
            }
        }
        n
    }

    /// Sets the value a particle parameter falls back to when the game gives
    /// none, which is always the case for an unpainted item.
    fn set_particle_param(&mut self, param: &str, value: &[f32]) -> usize {
        let class = if value.len() == 1 { "DistributionFloatParticleParameter" } else { "DistributionVectorParticleParameter" };
        let mut n = 0;
        for i in 0..self.pkg.exports.len() {
            if self.class(i) != class || !self.get_name(i, "ParameterName").is_some_and(|s| s.eq_ignore_ascii_case(param)) {
                continue;
            }
            match self.find(i, "Constant") {
                Some(p) if p.size == 4 * value.len() => {
                    for (k, x) in value.iter().enumerate() {
                        put_i32(self.data_mut(i), p.at + 4 * k, x.to_bits() as i32);
                    }
                }
                Some(_) => continue,
                None => {
                    let Some((start, _, _)) = props::bounds(&self.names, self.data(i)) else { continue };
                    let mut new = Vec::new();
                    if value.len() == 1 {
                        self.tag(&mut new, "Constant", "FloatProperty", 4, None);
                    } else {
                        self.tag(&mut new, "Constant", "StructProperty", 12, Some("Vector"));
                    }
                    for x in value {
                        new.extend_from_slice(&x.to_le_bytes());
                    }
                    self.data_mut(i).splice(start..start, new);
                }
            }
            n += 1;
        }
        n
    }

    /// Makes meshes use `painted` for material slot `slot`.
    fn redirect_meshes(&mut self, slot: usize, painted: i32) -> usize {
        let mut n = 0;
        for i in 0..self.pkg.exports.len() {
            let class = self.class(i);
            if class != "StaticMesh" && !class.starts_with("SkeletalMesh") || class.contains("Component") {
                continue;
            }
            let Some((_, end, _)) = props::bounds(&self.names, self.data(i)) else { continue };
            let d = self.data(i).to_vec();
            let mut hits = Vec::new();
            if class == "StaticMesh" {
                // Mesh section: material, three flags, first index, triangle
                // count, min and max vertex, material slot.
                let mut p = end;
                while p + 36 <= d.len() {
                    let v = |k: usize| i32_at(&d, p + 4 * k);
                    if (1..4).all(|k| matches!(v(k), 0 | 1)) && v(4) >= 0 && v(5) > 0 && v(6) >= 0 && v(7) >= v(6) && (0..32).contains(&v(8)) && self.is_material(v(0)) {
                        if v(8) as usize == slot {
                            hits.push(p);
                        }
                        p += 36;
                    } else {
                        p += 1;
                    }
                }
            } else {
                hits.extend(self.skeletal_slots(i).get(slot));
            }
            for h in hits {
                put_i32(self.data_mut(i), h, painted);
                n += 1;
            }
        }
        n
    }
}

/// Changes the paint settings list for one paint.
#[derive(Default)]
struct Overrides {
    colors: Vec<(String, Rgb)>,
    values: Vec<(String, Vec<f32>)>,
    materials: Option<Vec<i32>>,
    /// (material name, parameter, value)
    material_params: Vec<(String, String, Vec<f32>)>,
}

fn overrides(doc: &Doc, settings: usize, source: &Source) -> Overrides {
    let mut out = Overrides::default();
    let props = doc.props(settings);
    let list = props.iter().find(|p| p.name == "PaintToOverride" && doc.pkg.object_name(i32_at(doc.data(settings), p.at)) == source.object());
    let Some(sel) = list else { return out };
    let path = format!("{}.Overrides", sel.path.trim_end_matches(".PaintToOverride"));
    for r in doc.get_refs(settings, &path) {
        let Some(i) = usize::try_from(r).ok().and_then(|r| r.checked_sub(1)).filter(|i| *i < doc.pkg.exports.len()) else { continue };
        let ps = doc.props(i);
        let d = doc.data(i);
        let floats = |p: &Prop| (0..p.size / 4).map(|k| f32_at(d, p.at + 4 * k)).collect::<Vec<_>>();
        let sibling = |p: &Prop, name: &str| {
            let base = p.path.rsplit_once('.').map(|x| x.0).unwrap_or("");
            ps.iter().find(|q| q.path == format!("{base}.{name}"))
        };
        let class = doc.class(i);
        match class.as_str() {
            "ProductOverride_ParticleSystemColorParameter_TA" => {
                for p in ps.iter().filter(|p| p.name == "PaintParameterName") {
                    let param = doc.names.name(i32_at(d, p.at)).to_string();
                    let paint = sibling(p, "Paint").map(|q| i32_at(d, q.at)).unwrap_or(0);
                    let variant = sibling(p, "PaintType").map(|q| doc.names.name(i32_at(d, q.at)).to_string()).unwrap_or_default();
                    let color = if paint == 0 {
                        sibling(p, "CustomColor").map(|q| [0, 4, 8].map(|k| f32_at(d, q.at + k)))
                    } else {
                        let object = doc.pkg.object_name(paint);
                        OFFICIAL_PAINTS.iter().find(|o| o.object == object).map(|o| Source::Official(o).color(&variant))
                    };
                    if let Some(c) = color {
                        out.colors.push((param, c));
                    }
                }
            }
            "ProductOverride_ParticleSystemFloatParameter_TA" | "ProductOverride_ParticleSystemVectorParameter_TA" => {
                for p in ps.iter().filter(|p| p.name == "Key") {
                    if let Some(v) = sibling(p, "Value").filter(|v| v.size == 4 || v.size == 12) {
                        out.values.push((doc.names.name(i32_at(d, p.at)).to_string(), floats(v)));
                    }
                }
            }
            "ProductOverride_Materials_TA" => {
                out.materials = ps.iter().find(|p| p.path == "Materials").map(|p| doc.refs(i, p));
            }
            "ProductOverride_MaterialParameter_TA" => {
                let material = doc.get_name(i, "MaterialName").unwrap_or_default();
                for p in ps.iter().filter(|p| p.name == "ParameterName" && (p.path.starts_with("Vector") || p.path.starts_with("Scalar"))) {
                    if let Some(v) = sibling(p, "ParameterValue").filter(|v| v.size == 4 || v.size == 16) {
                        out.material_params.push((material.clone(), doc.names.name(i32_at(d, p.at)).to_string(), floats(v)));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The product asset to paint and its paint settings.
fn find_settings(doc: &Doc, object: &str) -> Option<(usize, usize)> {
    let assets: Vec<usize> = (0..doc.pkg.exports.len()).filter(|&i| doc.class(i).starts_with("ProductAsset_")).collect();
    let settings = |a: usize| {
        doc.get_refs(a, "Attributes").into_iter().filter_map(|r| usize::try_from(r).ok()?.checked_sub(1)).find(|&i| i < doc.pkg.exports.len() && doc.class(i) == "ProductAttribute_PaintSettings_TA")
    };
    let named = assets.iter().copied().find(|&a| doc.pkg.name(doc.pkg.exports[a].name).eq_ignore_ascii_case(object));
    if let Some(a) = named {
        return settings(a).map(|s| (a, s));
    }
    assets.into_iter().find_map(|a| settings(a).map(|s| (a, s)))
}

/// Shows the default attachment as its painted twin: the game swaps them
/// when its "Painted" event fires.
fn use_painted_attachments(doc: &mut Doc) -> usize {
    let mut n = 0;
    for i in 0..doc.pkg.exports.len() {
        if !doc.class(i).starts_with("FXActor") {
            continue;
        }
        let ps = doc.props(i);
        let has_painted = |field: &str| -> Vec<Prop> {
            ps.iter()
                .filter(|p| p.name == field && p.path.starts_with("Attachments[") && doc.refs(i, p).iter().any(|r| doc.pkg.object_name(*r) == "Painted"))
                .filter_map(|p| ps.iter().find(|c| c.path == p.path.replace(&format!(".{field}"), ".Component")).cloned())
                .collect()
        };
        let normal = has_painted("DetachAny");
        let mut painted = has_painted("AttachAll");
        if painted.is_empty() {
            painted = has_painted("AttachAny");
        }
        for (k, c) in normal.iter().enumerate() {
            if let Some(p) = painted.get(k).or(painted.last()) {
                let v = i32_at(doc.data(i), p.at);
                put_i32(doc.data_mut(i), c.at, v);
                n += 1;
            }
        }
    }
    n
}

/// The item itself in its package. `None` in a file not made like the others.
pub fn find_asset(file: &[u8], package: &str, asset: &AssetRef, keys: &KeyRing) -> Option<usize> {
    let doc = Doc::open(file, package, keys).ok()?;
    let found: Vec<usize> = (0..doc.pkg.exports.len()).filter(|&i| doc.class(i).starts_with("ProductAsset_")).collect();
    let at = |i: &&usize| doc.pkg.path(**i as i32 + 1).eq_ignore_ascii_case(&asset.asset_path);
    let named = |i: &&usize| asset.object_name.as_deref().is_some_and(|n| doc.pkg.name(doc.pkg.exports[**i].name).eq_ignore_ascii_case(n));
    found.iter().find(at).or_else(|| found.iter().find(named)).copied()
}

/// Moves the item `asset` of a package to `path`, where the game looks for the
/// owned one. Items are not all kept at the same depth: some are in a folder
/// of their package ("explosion_b89.FX.explosion_b89").
pub fn put_in_place(file: Vec<u8>, package: &str, asset: usize, path: &str, keys: &KeyRing) -> Result<Vec<u8>> {
    let mut doc = Doc::open(&file, package, keys)?;
    let pkg = &mut doc.pkg;
    if asset >= pkg.exports.len() || path.is_empty() || pkg.path(asset as i32 + 1).eq_ignore_ascii_case(path) {
        return Ok(file);
    }
    let folder = |pkg: &EditPackage, i: usize| pkg.object_name(pkg.exports[i].class) == "Package";
    let (folders, name) = path.rsplit_once('.').unwrap_or(("", path));
    let mut outer = 0;
    for part in folders.split('.').filter(|p| !p.is_empty()) {
        let there = (0..pkg.exports.len()).find(|&i| folder(pkg, i) && pkg.exports[i].outer == outer && pkg.name(pkg.exports[i].name).eq_ignore_ascii_case(part));
        outer = 1 + match there {
            Some(i) => i as i32,
            None => {
                let all: Vec<usize> = (0..pkg.exports.len()).filter(|&i| folder(pkg, i)).collect();
                let like = all.iter().find(|&&i| (pkg.exports[i].outer == 0) == (outer == 0)).or(all.first());
                let mut new = pkg.exports[*like.ok_or_else(|| Error::msg(format!("{package}: no folder to copy")))?].clone();
                new.outer = outer;
                new.name = pkg.split_name(part);
                pkg.add_export(new);
                pkg.exports.len() as i32 - 1
            }
        };
    }
    // What already has this place and name steps aside.
    let class = pkg.exports[asset].class;
    let twin = (0..pkg.exports.len()).find(|&i| i != asset && pkg.exports[i].class == class && pkg.exports[i].outer == outer && pkg.name(pkg.exports[i].name).eq_ignore_ascii_case(name));
    if let Some(i) = twin {
        pkg.exports[i].name = [pkg.name_index(&format!("{name}_Orig")), 0];
    }
    pkg.exports[asset].outer = outer;
    pkg.exports[asset].name = pkg.split_name(name);
    let out = pkg.write().map_err(|e| Error::msg(e.to_string()))?;
    drop(doc);
    Package::open(&out, package, keys)?;
    Ok(out)
}

/// Stops the game from painting the item with the owned item's inventory
/// paint: removes the paint settings from every product asset of the package.
/// Without them the game shows the package as it is, painted by Wrap or not.
/// Returns the file unchanged when there is nothing to remove.
pub fn detach_inventory_paint(file: &[u8], package: &str, keys: &KeyRing) -> Result<Vec<u8>> {
    // Nothing to detach in a package without paint settings, or one this
    // reader does not fully understand (it was already checked when built).
    let Ok(pkg) = Package::open(file, package, keys) else { return Ok(file.to_vec()) };
    if !pkg.exports.iter().any(|e| pkg.class_of(e) == "ProductAttribute_PaintSettings_TA") {
        return Ok(file.to_vec());
    }
    drop(pkg);
    let mut doc = Doc::open(file, package, keys)?;
    let mut removed = 0;
    for a in 0..doc.pkg.exports.len() {
        if !doc.class(a).starts_with("ProductAsset_") {
            continue;
        }
        let Some(p) = doc.find(a, "Attributes") else { continue };
        let refs = doc.refs(a, &p);
        let keep: Vec<i32> = refs
            .iter()
            .copied()
            .filter(|&r| {
                let i = r as usize;
                !(r > 0 && i <= doc.pkg.exports.len() && doc.class(i - 1) == "ProductAttribute_PaintSettings_TA")
            })
            .collect();
        if keep.len() == refs.len() {
            continue;
        }
        let mut value = (keep.len() as i32).to_le_bytes().to_vec();
        for r in &keep {
            value.extend_from_slice(&r.to_le_bytes());
        }
        let d = doc.data_mut(a);
        put_i32(d, p.at - 8, value.len() as i32);
        d.splice(p.at..p.at + p.size, value);
        removed += refs.len() - keep.len();
    }
    if removed == 0 {
        return Ok(file.to_vec());
    }
    let out = doc.pkg.write().map_err(|e| Error::msg(e.to_string()))?;
    drop(doc);
    Package::open(&out, package, keys)?;
    Ok(out)
}

/// Paints the item `object` of a package. Returns the new file, or an error
/// when the item has no painted look Wrap can reach.
pub fn paint_package(file: &[u8], package: &str, object: &str, keys: &KeyRing, source: Source) -> Result<Vec<u8>> {
    let mut doc = Doc::open(file, package, keys)?;
    let none = || Error::msg("Cet item n'a pas de version peinte dans le jeu.");
    let (asset, settings) = find_settings(&doc, object).ok_or_else(none)?;

    // Main parameter, then the extra ones this item enables.
    let main = doc.get_name(settings, "PaintParameterName").unwrap_or_else(|| "CustomColor".into());
    let variant = doc.get_name(settings, "PaintType").unwrap_or_default();
    let over = overrides(&doc, settings, &source);
    let mut params: Vec<(String, Rgb)> = vec![(main, source.color(&variant))];
    for p in doc.props(settings).iter().filter(|p| p.path.starts_with("PaintAdditionalParameters[") && p.name == "ParameterName") {
        let base = p.path.trim_end_matches("ParameterName").to_string();
        if doc.get_bool(settings, &format!("{base}bEnabled")) {
            let v = doc.get_name(settings, &format!("{base}PaintVariant")).unwrap_or_default();
            params.push((doc.names.name(i32_at(doc.data(settings), p.at)).to_string(), source.color(&v)));
        }
    }
    for (name, c) in &over.colors {
        match params.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
            Some(p) => p.1 = *c,
            None => params.push((name.clone(), *c)),
        }
    }

    // Materials: use the painted one in each slot and give it its colours.
    let mut changed = 0;
    let painted = over.materials.clone().unwrap_or_else(|| doc.get_refs(settings, "MaterialGroups.Materials"));
    let mut targets: Vec<usize> = Vec::new();
    for (slot, &r) in painted.iter().enumerate() {
        if r == 0 {
            continue;
        }
        if let Some(p) = doc.find(asset, "Skin") {
            if slot == 0 {
                put_i32(doc.data_mut(asset), p.at, r);
            }
        } else {
            doc.redirect_meshes(slot, r);
        }
        targets.extend(doc.mic(r));
    }
    if doc.class(asset) == "ProductAsset_Body_TA" && doc.get_bool(settings, "bPaintBody") {
        let (name, c) = params[0].clone();
        changed += doc.paint_body(asset, &name, c);
    }
    let particles = doc.get_bool(settings, "bPaintParticles");
    if targets.is_empty() {
        // No painted twin: the game sets the parameter on what is there.
        targets = (0..doc.pkg.exports.len())
            .filter(|&i| {
                doc.mic(i as i32 + 1).is_some()
                    && doc.props(i).iter().any(|p| p.path.starts_with("VectorParameterValues[") && p.name == "ParameterName" && params.iter().any(|(n, _)| doc.names.name(i32_at(doc.data(i), p.at)).eq_ignore_ascii_case(n)))
            })
            .collect();
    }
    targets.dedup();
    for &i in &targets {
        for (k, (name, c)) in params.iter().enumerate() {
            // Extra parameters only where the material already knows them.
            let known = k == 0 || doc.props(i).iter().any(|p| p.path.starts_with("VectorParameterValues[") && p.name == "ParameterName" && doc.names.name(i32_at(doc.data(i), p.at)).eq_ignore_ascii_case(name));
            if known || !particles {
                changed += doc.set_material_param(i, name, &[c[0], c[1], c[2], 1.0]) as usize;
            }
        }
    }
    for (material, param, value) in &over.material_params {
        for i in 0..doc.pkg.exports.len() {
            if doc.mic(i as i32 + 1).is_some() && doc.pkg.name(doc.pkg.exports[i].name).eq_ignore_ascii_case(material) {
                changed += doc.set_material_param(i, param, value) as usize;
            }
        }
    }

    // Effects: painted particle systems and their colours.
    if particles {
        changed += use_painted_attachments(&mut doc);
        for (name, c) in &params {
            changed += doc.set_particle_param(name, c);
        }
        for (name, v) in &over.values {
            changed += doc.set_particle_param(name, v);
        }
        // Light the boost casts on the car.
        let glow = params[0].1;
        for i in 0..doc.pkg.exports.len() {
            if doc.class(i).starts_with("FXActor") {
                if let Some(p) = doc.find(i, "CarBoostGlowColor") {
                    put_rgb(doc.data_mut(i), p.at, glow);
                }
            }
        }
    }
    if changed == 0 {
        return Err(none());
    }
    let out = doc.pkg.write().map_err(|e| Error::msg(e.to_string()))?;
    drop(doc);
    // Never hand back a package that does not read back.
    Package::open(&out, package, keys)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::upk::edit::Import;

    /// A package holding `Pack.Item`, an item, next to the picture it needs.
    fn pack(key: &[u8; 32]) -> Vec<u8> {
        let file = crate::testkit::fake_texture_package("Picture", key, 64, 64, 0xF800);
        let mut pkg = EditPackage::open(&file, &[*key]).unwrap();
        for (class, name, outer) in [("Package", "Pack", 0), ("ProductAsset_Wheel_TA", "Item", 2)] {
            let class = [pkg.name_index(class), 0];
            pkg.imports.push(Import { class_package: [0, 0], class_name: [0, 0], outer: 0, name: class });
            let mut e = pkg.exports[0].clone();
            (e.class, e.outer, e.name) = (-(pkg.imports.len() as i32), outer, pkg.split_name(name));
            e.data = vec![0; 12].into();
            pkg.add_export(e);
        }
        pkg.write().unwrap()
    }

    #[test]
    fn an_item_goes_where_the_game_looks_for_it() {
        let key = [9u8; 32];
        let keys = KeyRing { all: vec![key], ..Default::default() };
        let file = pack(&key);
        let item = AssetRef { asset_package: "Pack".into(), asset_path: "Pack.Item".into(), object_name: Some("Item".into()), is_multi_asset_package: false };
        let at = find_asset(&file, "Pack_SF.upk", &item, &keys).unwrap();
        let before = EditPackage::open(&file, &[key]).unwrap();
        for path in ["Pack.Item", "Pack.FX.Item", "Other.Item", "Other.FX.Item_2", "Item"] {
            let out = put_in_place(file.clone(), "Pack_SF.upk", at, path, &keys).unwrap();
            let after = EditPackage::open(&out, &[key]).unwrap();
            assert_eq!(after.path(at as i32 + 1), path);
            assert!(before.exports.iter().zip(&after.exports).all(|(a, b)| a.data == b.data), "{path}: nothing else changes");
            assert_eq!(after.path(1), "Picture");
        }
        let two = put_in_place(file, "Pack_SF.upk", at, "Other.FX.Item_2", &keys).unwrap();
        let name = EditPackage::open(&two, &[key]).unwrap().exports[at].name;
        assert_eq!(name[1], 3, "the game keeps the number apart");
    }
}
