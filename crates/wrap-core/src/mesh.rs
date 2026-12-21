// Wrap — GPL-3.0-only.
//! Reads the shape of the ball and of cars from the user's own game files, to
//! show them turning in the app. Nothing of it is stored or shipped.
//!
//! The vertex buffers are found by their layout (sizes that repeat and
//! agree), so the parts of the format Wrap does not need are not decoded.

use crate::upk::package::Package;
use crate::upk::props;
use serde::Serialize;

/// Triangles with one position, normal and texture position per vertex.
#[derive(Debug, Serialize)]
pub struct Mesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u32>,
    /// Which triangles show the picture: `[first index, count]`. The rest is
    /// drawn plain (a car's chassis).
    pub shown: Vec<[u32; 2]>,
}

fn half_to_f32(h: u16) -> f32 {
    let (sign, exp, frac) = (if h >> 15 == 1 { -1.0 } else { 1.0 }, (h >> 10 & 31) as i32, (h & 1023) as f32 / 1024.0);
    sign * if exp == 0 { frac * 2f32.powi(-14) } else { (1.0 + frac) * 2f32.powi(exp - 15) }
}

pub fn static_mesh(pkg: &Package, name: &str) -> Option<Mesh> {
    let e = pkg.exports.iter().find(|e| pkg.class_of(e) == "StaticMesh" && pkg.name(e.name) == name)?;
    read(&e.data)
}

/// The body of a car: the largest skeletal mesh of its package.
pub fn car(pkg: &Package) -> Option<Mesh> {
    let e = pkg.exports.iter().filter(|e| pkg.class_of(e) == "SkeletalMesh").max_by_key(|e| e.data.len())?;
    let (_, end, _) = props::bounds(pkg, &e.data)?;
    // After the bounds, the materials, one per part of the car.
    let d = &e.data;
    let i = |o: usize| d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()));
    let count = usize::try_from(i(end + 28)?).ok().filter(|n| (1..=16).contains(n))?;
    let chassis: Vec<bool> = (0..count).map(|k| i(end + 32 + 4 * k).map(|r| object_name(pkg, r).to_ascii_lowercase().contains("chassis"))).collect::<Option<_>>()?;
    read_car(d, end, &chassis)
}

fn object_name(pkg: &Package, r: i32) -> &str {
    if r > 0 {
        pkg.exports.get(r as usize - 1).map(|e| pkg.name(e.name)).unwrap_or_default()
    } else {
        pkg.imports.get((-r) as usize - 1).map(|m| pkg.name(m.name)).unwrap_or_default()
    }
}

fn read_car(d: &[u8], from: usize, chassis: &[bool]) -> Option<Mesh> {
    let u = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let half = |o: usize| half_to_f32(u16::from_le_bytes([d[o], d[o + 1]]));
    // Parts: material (2), chunk (2), first index (4), triangles (4), one
    // byte; each starts where the last one ends. Their triangles follow.
    let (parts, indices, after) = (from..d.len().saturating_sub(64)).find_map(|o| {
        let n = u(o)? as usize;
        if !(1..=16).contains(&n) || o + 4 + 13 * n + 24 > d.len() {
            return None;
        }
        let mut parts = Vec::new();
        let mut next = 0u32;
        for k in 0..n {
            let p = o + 4 + 13 * k;
            let (material, first, triangles) = (u16::from_le_bytes([d[p], d[p + 1]]) as usize, u(p + 4)?, u(p + 8)?);
            if material >= chassis.len() || first != next || !(1..500_000).contains(&triangles) {
                return None;
            }
            parts.push((material, first, 3 * triangles));
            next += 3 * triangles;
        }
        // Element size and count of the triangles, a few bytes further.
        let end = o + 4 + 13 * n;
        (end..end + 16).find_map(|q| {
            let size = u(q)? as usize;
            let bytes = (matches!(size, 2 | 4) && u(q + 4)? == next).then(|| d.get(q + 8..q + 8 + size * next as usize)).flatten()?;
            let list: Vec<u32> = bytes.chunks_exact(size).map(|b| if size == 2 { u16::from_le_bytes([b[0], b[1]]) as u32 } else { u32::from_le_bytes(b.try_into().unwrap()) }).collect();
            Some((parts.clone(), list, q + 8 + bytes.len()))
        })
    })?;
    // Vertices: stride and count, then tangent (4), normal (4), bones (8),
    // position (12), texture position (2 × 2).
    let n = *indices.iter().max()? as usize + 1;
    let (at, stride) = (after..d.len().saturating_sub(8)).find_map(|o| {
        let stride = u(o)? as usize;
        ((32..=64).contains(&stride) && u(o + 4)? as usize == n && o + 8 + stride * n <= d.len()).then_some((o + 8, stride))
    })?;
    let mut positions: Vec<f32> = (0..n).flat_map(|v| [16, 20, 24].map(|k| f32::from_bits(u(at + stride * v + k).unwrap_or(0)))).collect();
    if positions.iter().any(|v| !v.is_finite() || v.abs() > 10_000.0) {
        return None;
    }
    // Centred, longest half-size 1.
    let range: Vec<(f32, f32)> = (0..3).map(|c| positions.iter().skip(c).step_by(3).fold((f32::MAX, f32::MIN), |r, &v| (r.0.min(v), r.1.max(v)))).collect();
    let size = range.iter().map(|r| (r.1 - r.0) / 2.0).fold(0.0, f32::max);
    if size <= 0.0 {
        return None;
    }
    for (k, v) in positions.iter_mut().enumerate() {
        *v = (*v - (range[k % 3].0 + range[k % 3].1) / 2.0) / size;
    }
    Some(Mesh {
        positions,
        normals: (0..n).flat_map(|v| [4, 5, 6].map(|k| d[at + stride * v + k] as f32 / 127.5 - 1.0)).collect(),
        uvs: (0..n).flat_map(|v| [28, 30].map(|k| half(at + stride * v + k))).collect(),
        shown: parts.iter().filter(|p| !chassis[p.0]).map(|p| [p.1, p.2]).collect(),
        indices,
    })
}

fn read(d: &[u8]) -> Option<Mesh> {
    let u = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let f = |o: usize| f32::from_bits(u(o).unwrap_or(0));
    // Positions: stride 12 and count, written twice, then the vertices.
    let (at, n) = (0..d.len().saturating_sub(16)).find_map(|o| {
        let n = u(o + 4)?;
        let ok = u(o)? == 12 && u(o + 8)? == 12 && u(o + 12)? == n && (8..65_536).contains(&n) && o + 16 + 12 * n as usize <= d.len();
        ok.then_some((o + 16, n as usize))
    })?;
    // Then: one texture position, stride 12, count, half precision; stride
    // and count again; tangent (4), normal (4), texture position (2 × 2).
    let next = at + 12 * n;
    let want = [1, 12, n as u32, 0, 12, n as u32];
    if (0..6).any(|k| u(next + 4 * k) != Some(want[k])) || next + 24 + 12 * n > d.len() {
        return None;
    }
    let attributes = next + 24;
    // Triangles: size 2, count, then the vertex numbers.
    let (indices_at, count) = (attributes + 12 * n..d.len().saturating_sub(8)).find_map(|o| {
        let m = u(o + 4)? as usize;
        (u(o)? == 2 && m > 0 && m % 3 == 0 && o + 8 + 2 * m <= d.len()).then_some((o + 8, m))
    })?;
    let indices: Vec<u32> = d[indices_at..indices_at + 2 * count].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32).collect();
    if indices.iter().any(|&i| i as usize >= n) {
        return None;
    }
    let positions: Vec<f32> = (0..3 * n).map(|k| f(at + 4 * k)).collect();
    let size = positions.iter().fold(0f32, |m, v| m.max(v.abs()));
    if !size.is_finite() || size == 0.0 {
        return None;
    }
    let vertex = |i: usize| &d[attributes + 12 * i..attributes + 12 * i + 12];
    Some(Mesh {
        positions: positions.iter().map(|v| v / size).collect(),
        normals: (0..n).flat_map(|i| [4, 5, 6].map(|k| vertex(i)[k] as f32 / 127.5 - 1.0)).collect(),
        uvs: (0..n).flat_map(|i| [8, 10].map(|k| half_to_f32(u16::from_le_bytes([vertex(i)[k], vertex(i)[k + 1]])))).collect(),
        shown: vec![[0, indices.len() as u32]],
        indices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats() {
        for (h, v) in [(0x0000, 0.0), (0x3800, 0.5), (0x3c00, 1.0), (0xc000, -2.0)] {
            assert_eq!(half_to_f32(h), v);
        }
    }

    #[test]
    fn unknown_layouts_are_refused() {
        assert!(read(&[]).is_none());
        assert!(read(&[12; 400]).is_none());
        assert!(read_car(&[1; 400], 0, &[false]).is_none());
    }
}
