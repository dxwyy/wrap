// Wrap — GPL-3.0-only.
//! Reads the tagged property list of an export (UE3 layout as used by the
//! game), including nested structs and arrays of structs, and returns every
//! leaf with the offset of its value inside the export data.

use super::package::Package;

#[derive(Debug, Clone)]
pub struct Prop {
    /// Dotted path, e.g. `VectorParameterValues[1].ParameterValue`.
    pub path: String,
    pub name: String,
    pub ty: String,
    /// Struct name for StructProperty, enum name for ByteProperty.
    pub inner: String,
    /// Offset of the value inside the export data.
    pub at: usize,
    pub size: usize,
}

fn i32_at(d: &[u8], o: usize) -> Option<i32> {
    d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()))
}

fn list(pkg: &Package, d: &[u8], mut p: usize, prefix: &str, out: &mut Vec<Prop>, depth: usize) -> Option<usize> {
    if depth > 8 {
        return None;
    }
    let valid = |i: i32| i >= 0 && (i as usize) < pkg.names.len();
    for _ in 0..2000 {
        let name = pkg.name(i32_at(d, p).filter(|i| valid(*i))?).to_string();
        if name == "None" {
            return Some(p + 8);
        }
        let ty = pkg.name(i32_at(d, p + 8).filter(|i| valid(*i))?).to_string();
        if !ty.ends_with("Property") {
            return None;
        }
        let size = usize::try_from(i32_at(d, p + 16)?).ok()?;
        let index = i32_at(d, p + 20)?;
        p += 24;
        let mut inner = String::new();
        match ty.as_str() {
            "StructProperty" | "ByteProperty" => {
                inner = pkg.name(i32_at(d, p).filter(|i| valid(*i))?).to_string();
                p += 8;
            }
            "BoolProperty" => {
                d.get(p)?;
                let path = format!("{prefix}{name}");
                out.push(Prop { path, name, ty, inner, at: p, size: 1 });
                p += 1;
                continue;
            }
            _ => {}
        }
        let value = d.get(p..p + size)?;
        let path = if index != 0 { format!("{prefix}{name}[{index}]") } else { format!("{prefix}{name}") };
        let mut nested = false;
        if ty == "StructProperty" && !matches!(inner.as_str(), "LinearColor" | "Color" | "Vector" | "Guid" | "Rotator" | "Vector2D") {
            let mut sub = Vec::new();
            if list(pkg, value, 0, &format!("{path}."), &mut sub, depth + 1) == Some(size) {
                // The struct itself first, then its fields.
                out.push(Prop { path: path.clone(), name: name.clone(), ty: ty.clone(), inner: inner.clone(), at: p, size });
                out.extend(sub.into_iter().map(|mut s| {
                    s.at += p;
                    s
                }));
                nested = true;
            }
        } else if ty == "ArrayProperty" && size >= 4 {
            let count = i32_at(value, 0)?;
            let mut q = 4;
            let mut sub = Vec::new();
            let mut ok = count > 0;
            for k in 0..count.max(0) {
                match list(pkg, value, q, &format!("{path}[{k}]."), &mut sub, depth + 1) {
                    Some(e) => q = e,
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok && q == size {
                // The array itself first (inner = "structs"), then its fields.
                out.push(Prop { path: path.clone(), name: name.clone(), ty: ty.clone(), inner: "structs".into(), at: p, size });
                out.extend(sub.into_iter().map(|mut s| {
                    s.at += p;
                    s
                }));
                nested = true;
            }
        }
        if !nested {
            out.push(Prop { path, name, ty, inner, at: p, size });
        }
        p += size;
    }
    None
}

/// All properties of an export, or None when its data does not start with a
/// property list. Objects start with a 4-byte net index, sometimes not.
pub fn read(pkg: &Package, data: &[u8]) -> Option<Vec<Prop>> {
    bounds(pkg, data).map(|(_, _, props)| props)
}

/// Same, with the offsets where the list starts and where it ends.
pub fn bounds(pkg: &Package, data: &[u8]) -> Option<(usize, usize, Vec<Prop>)> {
    for start in [4usize, 0, 8] {
        let mut out = Vec::new();
        if let Some(end) = list(pkg, data, start, "", &mut out, 0) {
            return Some((start, end, out));
        }
    }
    None
}
