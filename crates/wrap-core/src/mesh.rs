// Wrap — GPL-3.0-only.
//! Reads the shape of a static mesh from the user's own game files, to show
//! the ball turning in the app. Nothing of it is stored or shipped.
//!
//! The vertex buffers are found by their layout (sizes that repeat and
//! agree), so the parts of the format Wrap does not need are not decoded.

use crate::upk::package::Package;
use serde::Serialize;

/// Triangles with one position, normal and texture position per vertex.
#[derive(Debug, Serialize)]
pub struct Mesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u16>,
}

fn half_to_f32(h: u16) -> f32 {
    let (sign, exp, frac) = (if h >> 15 == 1 { -1.0 } else { 1.0 }, (h >> 10 & 31) as i32, (h & 1023) as f32 / 1024.0);
    sign * if exp == 0 { frac * 2f32.powi(-14) } else { (1.0 + frac) * 2f32.powi(exp - 15) }
}

pub fn static_mesh(pkg: &Package, name: &str) -> Option<Mesh> {
    let e = pkg.exports.iter().find(|e| pkg.class_of(e) == "StaticMesh" && pkg.name(e.name) == name)?;
    read(&e.data)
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
    let indices: Vec<u16> = d[indices_at..indices_at + 2 * count].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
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
    }
}
