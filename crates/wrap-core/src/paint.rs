// Wrap — GPL-3.0-only.
//! Recolours an item by changing the colour values stored in its package:
//! material colour parameters, particle colour parameters and the colour
//! tables of particle modules. Hue changes; intensity (glow) is kept, and
//! near-white values (brightness scales, highlights) are left alone.
//! Sizes, speeds and every other number stay untouched.

use crate::upk::crypto::KeyRing;
use crate::upk::package::Package;
use crate::upk::props::{self, Prop};
use crate::upk::repack::Unpacked;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// A paint: a display name and an sRGB colour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Paint {
    pub name: String,
    pub rgb: [u8; 3],
}

/// The game's standard paint names, with close colours.
pub const PAINTS: [(&str, [u8; 3]); 13] = [
    ("Crimson", [0xd0, 0x24, 0x24]),
    ("Lime", [0x86, 0xd9, 0x2a]),
    ("Black", [0x1a, 0x1a, 0x1a]),
    ("Sky Blue", [0x2d, 0xb4, 0xf0]),
    ("Cobalt", [0x2f, 0x56, 0xe0]),
    ("Burnt Sienna", [0x9a, 0x46, 0x1e]),
    ("Forest Green", [0x2f, 0x8a, 0x3e]),
    ("Purple", [0x8e, 0x35, 0xd6]),
    ("Pink", [0xf2, 0x6c, 0xb4]),
    ("Orange", [0xf5, 0x82, 0x1f]),
    ("Grey", [0x8a, 0x8a, 0x8a]),
    ("Titanium White", [0xf4, 0xf4, 0xf4]),
    ("Saffron", [0xf5, 0xd0, 0x2a]),
];

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max <= f32::EPSILON { 0.0 } else { d / max };
    (h, s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + m, g + m, b + m]
}

/// Values this unsaturated are whites/greys (brightness scales): kept as is.
const NEUTRAL: f32 = 0.10;

/// New colour for one stored value. Works on linear HDR values (they can go
/// well above 1 for glowing effects): the brightest channel is kept.
pub fn recolor(c: [f32; 3], target: [u8; 3]) -> [f32; 3] {
    let m = c[0].max(c[1]).max(c[2]);
    if !m.is_finite() || m <= 1e-6 || c.iter().any(|v| *v < 0.0) {
        return c;
    }
    let (_, s, _) = rgb_to_hsv(c[0] / m, c[1] / m, c[2] / m);
    if s < NEUTRAL {
        return c;
    }
    let t = target.map(|v| v as f32 / 255.0);
    let (th, ts, tv) = rgb_to_hsv(t[0], t[1], t[2]);
    // Greyscale paints (white, grey, black) drop the colour and set brightness.
    let factor = if ts < 0.15 { tv.max(0.12) } else { 1.0 };
    hsv_to_rgb(th, ts, 1.0).map(|v| v * m * factor)
}

fn f32_at(d: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}

fn put_f32(d: &mut [u8], o: usize, v: f32) {
    d[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn recolor_triplet(d: &mut [u8], o: usize, target: [u8; 3]) -> bool {
    let c = [f32_at(d, o), f32_at(d, o + 4), f32_at(d, o + 8)];
    let n = recolor(c, target);
    if n == c {
        return false;
    }
    for (k, v) in n.iter().enumerate() {
        put_f32(d, o + 4 * k, *v);
    }
    true
}

/// An 8-bit colour stored as B, G, R, A.
fn recolor_bgra(d: &mut [u8], o: usize, target: [u8; 3]) -> bool {
    let c = [d[o + 2], d[o + 1], d[o]].map(|v| v as f32 / 255.0);
    let n = recolor(c, target);
    if n == c {
        return false;
    }
    let to = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    d[o + 2] = to(n[0]);
    d[o + 1] = to(n[1]);
    d[o] = to(n[2]);
    true
}

/// A baked distribution table: [min, max, then RGB triplets].
fn recolor_table(d: &mut [u8], o: usize, size: usize, target: [u8; 3]) -> usize {
    if size < 4 {
        return 0;
    }
    let count = i32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    if count < 5 || (count - 2) % 3 != 0 || size != 4 + 4 * count as usize {
        return 0;
    }
    let first = o + 4;
    let mut changed = 0;
    for k in 0..((count - 2) / 3) as usize {
        if recolor_triplet(d, first + 8 + 12 * k, target) {
            changed += 1;
        }
    }
    if changed > 0 {
        let vals: Vec<f32> = (0..(count - 2) as usize).map(|k| f32_at(d, first + 8 + 4 * k)).collect();
        put_f32(d, first, vals.iter().cloned().fold(f32::INFINITY, f32::min));
        put_f32(d, first + 4, vals.iter().cloned().fold(f32::NEG_INFINITY, f32::max));
    }
    changed
}

const COLOR_MODULES: [(&str, &str); 3] = [
    ("ParticleModuleColor", "StartColor"),
    ("ParticleModuleColorOverLife", "ColorOverLife"),
    ("ParticleModuleColorScaleOverLife", "ColorScaleOverLife"),
];

fn name_value(pkg: &Package, data: &[u8], p: &Prop) -> String {
    data.get(p.at..p.at + 4).map(|b| pkg.name(i32::from_le_bytes(b.try_into().unwrap())).to_string()).unwrap_or_default()
}

/// Recolours a package. Returns the new file and how many values changed.
pub fn recolor_package(file: &[u8], package_name: &str, keys: &KeyRing, target: [u8; 3]) -> Result<(Vec<u8>, usize)> {
    let pkg = Package::open(file, package_name, keys)?;
    let mut un = Unpacked::open(file, package_name, keys)?;
    let all: Vec<Option<Vec<Prop>>> = pkg.exports.iter().map(|e| props::read(&pkg, &e.data)).collect();

    // Distributions driven by a colour module are colours too.
    let mut colour_dists = HashSet::new();
    for (e, ps) in pkg.exports.iter().zip(&all) {
        let class = pkg.class_of(e);
        let Some(ps) = ps else { continue };
        for (module, prop) in COLOR_MODULES {
            if class != module {
                continue;
            }
            for p in ps.iter().filter(|p| p.path == format!("{prop}.Distribution") && p.ty == "ObjectProperty") {
                let idx = i32::from_le_bytes(e.data[p.at..p.at + 4].try_into().unwrap());
                if idx > 0 {
                    colour_dists.insert(idx as usize - 1);
                }
            }
        }
    }

    let mut changed = 0;
    for (i, (e, ps)) in pkg.exports.iter().zip(&all).enumerate() {
        let Some(ps) = ps else { continue };
        let class = pkg.class_of(e);
        let base = e.serial_offset;
        let d = &mut un.data;
        // Material colour parameters.
        if class.starts_with("MaterialInstance") {
            for p in ps.iter().filter(|p| p.path.starts_with("VectorParameterValues[") && p.path.ends_with(".ParameterValue") && p.inner == "LinearColor") {
                changed += recolor_triplet(d, base + p.at, target) as usize;
            }
        }
        // Particle colour parameters (CoreColor, GlowColor...) and the
        // distributions colour modules point to.
        if class.starts_with("DistributionVector") {
            let named_colour = ps.iter().any(|p| p.path == "ParameterName" && name_value(&pkg, &e.data, p).to_ascii_lowercase().contains("colo"));
            if named_colour || colour_dists.contains(&i) {
                for p in ps.iter().filter(|p| matches!(p.path.as_str(), "Constant" | "MinValueVec" | "MaxValueVec" | "MinInput" | "MaxInput") && p.inner == "Vector") {
                    changed += recolor_triplet(d, base + p.at, target) as usize;
                }
            }
        }
        // Boost/FX actors: the glow cast on the car (headlights, body) and
        // colour parameters handed to particles, as floats or as bytes.
        if class.starts_with("FXActor") || class.starts_with("FXTrait") {
            for p in ps.iter() {
                let leaf = p.path.rsplit('.').next().unwrap_or("");
                if p.inner == "LinearColor" && leaf.to_ascii_lowercase().contains("colo") {
                    changed += recolor_triplet(d, base + p.at, target) as usize;
                } else if p.inner == "Color" && p.size == 4 {
                    changed += recolor_bgra(d, base + p.at, target) as usize;
                }
            }
        }
        // Baked colour tables of particle modules.
        for (module, prop) in COLOR_MODULES {
            if class == module {
                for p in ps.iter().filter(|p| p.path == format!("{prop}.LookupTable") && p.ty == "ArrayProperty") {
                    changed += recolor_table(d, base + p.at, p.size, target);
                }
            }
        }
    }
    if changed == 0 {
        return Err(Error::msg("Cet item n'a aucune couleur que Wrap sait changer."));
    }
    Ok((un.to_file()?, changed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gold_becomes_pink_and_keeps_its_glow() {
        let gold = [2.5, 1.0, 0.125];
        let pink = recolor(gold, [0xf2, 0x6c, 0xb4]);
        assert!((pink[0] - 2.5).abs() < 1e-4, "brightest channel kept: {pink:?}");
        assert!(pink[2] > pink[1], "pink has more blue than green: {pink:?}");
    }

    #[test]
    fn whites_and_negatives_are_left_alone() {
        assert_eq!(recolor([1.0, 0.96, 0.95], [0x2f, 0x56, 0xe0]), [1.0, 0.96, 0.95]);
        assert_eq!(recolor([0.0, 0.0, 0.0], [0x2f, 0x56, 0xe0]), [0.0, 0.0, 0.0]);
        assert_eq!(recolor([-1.0, 0.5, 0.2], [0x2f, 0x56, 0xe0]), [-1.0, 0.5, 0.2]);
    }

    #[test]
    fn white_paint_removes_the_colour() {
        let w = recolor([1.5, 0.8, 0.2], [0xf4, 0xf4, 0xf4]);
        assert!((w[0] - w[1]).abs() < 1e-4 && (w[1] - w[2]).abs() < 1e-4, "{w:?}");
    }
}
