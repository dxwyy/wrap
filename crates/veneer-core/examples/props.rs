// Dev tool: prints the tagged properties of exports, with nested structs and
// arrays, to find where colours live. Read-only.
//     cargo run -p veneer-core --example props -- file.upk [ClassFilter]
use veneer_core::upk::{crypto::KeyRing, package::Package};

fn i32_at(d: &[u8], o: usize) -> Option<i32> {
    d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()))
}
fn f32_at(d: &[u8], o: usize) -> Option<f32> {
    d.get(o..o + 4).map(|b| f32::from_le_bytes(b.try_into().unwrap()))
}

/// Reads a property list at `p`; returns the end offset, or None if the
/// bytes do not look like one.
fn props(pkg: &Package, d: &[u8], mut p: usize, depth: usize, out: &mut Vec<String>) -> Option<usize> {
    let valid = |i: i32| i >= 0 && (i as usize) < pkg.names.len();
    let pad = "  ".repeat(depth);
    for _ in 0..400 {
        let n = i32_at(d, p).filter(|i| valid(*i))?;
        let name = pkg.name(n).to_string();
        if name == "None" {
            return Some(p + 8);
        }
        let ty = pkg.name(i32_at(d, p + 8).filter(|i| valid(*i))?).to_string();
        if !ty.ends_with("Property") {
            return None;
        }
        let size = usize::try_from(i32_at(d, p + 16)?).ok()?;
        let idx = i32_at(d, p + 20)?;
        p += 24;
        let mut extra = String::new();
        match ty.as_str() {
            "StructProperty" => {
                extra = pkg.name(i32_at(d, p)?).to_string();
                p += 8;
            }
            "ByteProperty" => {
                extra = pkg.name(i32_at(d, p)?).to_string();
                p += 8;
            }
            "BoolProperty" => {
                out.push(format!("{pad}{name}: bool = {}", d.get(p)?));
                p += 1;
                continue;
            }
            _ => {}
        }
        let v = d.get(p..p + size)?;
        let at = if idx != 0 { format!("[{idx}]") } else { String::new() };
        let shown = match (ty.as_str(), extra.as_str()) {
            ("StructProperty", "LinearColor") => format!("LinearColor({:.3}, {:.3}, {:.3}, {:.3})", f32_at(v, 0)?, f32_at(v, 4)?, f32_at(v, 8)?, f32_at(v, 12)?),
            ("StructProperty", "Color") => format!("Color(b{} g{} r{} a{})", v[0], v[1], v[2], v[3]),
            ("StructProperty", "Vector") => format!("Vector({:.3}, {:.3}, {:.3})", f32_at(v, 0)?, f32_at(v, 4)?, f32_at(v, 8)?),
            ("FloatProperty", _) => format!("{:.4}", f32_at(v, 0)?),
            ("IntProperty", _) | ("ObjectProperty", _) => format!("{}", i32_at(v, 0)?),
            ("NameProperty", _) | ("ByteProperty", _) if size == 8 => pkg.name(i32_at(v, 0)?).to_string(),
            ("StructProperty", s) => {
                let mut sub = Vec::new();
                if props(pkg, v, 0, depth + 1, &mut sub).is_some() {
                    out.push(format!("{pad}{name}{at}: {s} {{"));
                    out.extend(sub);
                    out.push(format!("{pad}}}"));
                    p += size;
                    continue;
                }
                format!("{s} raw {} bytes, floats {:?}", size, v.chunks(4).filter(|c| c.len() == 4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).take(8).collect::<Vec<_>>())
            }
            ("ArrayProperty", _) => {
                let count = i32_at(v, 0)?;
                // Array of structs: each element is a property list.
                let mut q = 4;
                let mut sub = Vec::new();
                let mut ok = count > 0;
                for k in 0..count.max(0) {
                    sub.push(format!("{pad}  [{k}]"));
                    match props(pkg, v, q, depth + 2, &mut sub) {
                        Some(e) => q = e,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok && q == v.len() {
                    out.push(format!("{pad}{name}: array[{count}] {{"));
                    out.extend(sub);
                    out.push(format!("{pad}}}"));
                    p += size;
                    continue;
                }
                format!("array[{count}] raw {} bytes, floats {:?}", size, v[4..].chunks(4).filter(|c| c.len() == 4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).take(12).collect::<Vec<_>>())
            }
            _ => format!("{} bytes", size),
        };
        out.push(format!("{pad}{name}{at}: {ty}{} = {shown}", if extra.is_empty() { String::new() } else { format!("<{extra}>") }));
        p += size;
    }
    None
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let file = std::path::Path::new(&a[1]).file_name().unwrap().to_string_lossy().to_string();
    let keys = KeyRing::load(veneer_core::BUNDLED_KEYS, veneer_core::BUNDLED_KEYS_MAP);
    let pkg = Package::open(&bytes, &file, &keys).unwrap();
    let filter = a.get(2).cloned().unwrap_or_default();
    for e in &pkg.exports {
        let class = pkg.class_of(e);
        if !filter.is_empty() && !class.contains(&filter) {
            continue;
        }
        let mut out = Vec::new();
        let start = [4usize, 0, 8].into_iter().find(|s| props(&pkg, &e.data, *s, 1, &mut Vec::new()).is_some());
        match start {
            Some(s) => {
                let end = props(&pkg, &e.data, s, 1, &mut out).unwrap();
                println!("== {class} {} ({} bytes, props end at {end})", pkg.name(e.name), e.data.len());
                for l in out {
                    println!("{l}");
                }
            }
            None => println!("== {class} {} ({} bytes): no property list", pkg.name(e.name), e.data.len()),
        }
    }
}
