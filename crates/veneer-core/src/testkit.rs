// Veneer — GPL-3.0-only.
//! Builds small fake packages that follow the real header layout, for tests
//! and for trying the app without the game. Never used by the app itself.
#![doc(hidden)]

use crate::upk::crypto::{encrypt_ecb, Key};
use std::io::Write;

const GARBAGE: i32 = 64;

fn fstring(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&((s.len() + 1) as i32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
    out.push(0);
}

struct Counts {
    names: usize,
    name_offset: i32,
    exports: i32,
    export_offset: i32,
    imports: i32,
    import_offset: i32,
    depends: i32,
    total: i32,
    chunks_rel: i32,
}

fn summary(c: &Counts) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&0x9E2A83C1u32.to_le_bytes());
    p.extend_from_slice(&868u16.to_le_bytes());
    p.extend_from_slice(&32u16.to_le_bytes());
    p.extend_from_slice(&c.total.to_le_bytes());
    fstring(&mut p, "None");
    p.extend_from_slice(&0u32.to_le_bytes()); // flags
    p.extend_from_slice(&(c.names as i32).to_le_bytes());
    p.extend_from_slice(&c.name_offset.to_le_bytes());
    for v in [c.exports, c.export_offset, c.imports, c.import_offset, c.depends, 0, 0, 0, 0] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    p.extend_from_slice(&[0xAB; 16]); // guid
    p.extend_from_slice(&0i32.to_le_bytes()); // generations
    p.extend_from_slice(&868u32.to_le_bytes()); // engine version
    p.extend_from_slice(&0u32.to_le_bytes()); // cooker version
    p.extend_from_slice(&0u32.to_le_bytes()); // compression flags
    p.extend_from_slice(&0i32.to_le_bytes()); // standard chunks
    p.extend_from_slice(&0u32.to_le_bytes()); // package source
    p.extend_from_slice(&0i32.to_le_bytes()); // additional packages
    p.extend_from_slice(&0i32.to_le_bytes()); // texture allocations
    p.extend_from_slice(&GARBAGE.to_le_bytes());
    p.extend_from_slice(&c.chunks_rel.to_le_bytes());
    p.extend_from_slice(&0i32.to_le_bytes()); // last block size
    p
}

/// UE3 compressed chunk: header, block sizes, zlib blocks.
pub fn zlib_chunk(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(data).unwrap();
    let z = enc.finish().unwrap();
    let mut out = Vec::new();
    for v in [0x9E2A83C1u32 as i32, 0x20000, z.len() as i32, data.len() as i32, z.len() as i32, data.len() as i32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&z);
    out
}

/// A package with tables (`names` and raw import/export entries) and one
/// zlib chunk holding `payload` at the depends offset.
/// `exports` receives the absolute offset of the payload and returns the
/// export table bytes.
fn build(names: &[&str], imports: &[u8], n_imports: i32, n_exports: i32, exports: impl Fn(i32) -> Vec<u8>, key: &Key, payload: Option<&[u8]>, body: &[u8]) -> Vec<u8> {
    let mut name_bytes = Vec::new();
    for n in names {
        fstring(&mut name_bytes, n);
        name_bytes.extend_from_slice(&0x0007_0010_0000_0000u64.to_le_bytes());
    }
    let probe = Counts { names: names.len(), name_offset: 0, exports: 0, export_offset: 0, imports: 0, import_offset: 0, depends: 0, total: 0, chunks_rel: 0 };
    let name_offset = summary(&probe).len() as i32;
    let import_offset = name_offset + name_bytes.len() as i32;
    let export_offset = import_offset + imports.len() as i32;
    let export_len = exports(0).len() as i32;
    let depends = export_offset + export_len;
    let tables_len = (depends - name_offset) as usize;

    let chunk = payload.map(zlib_chunk);
    let unc_size = payload.map_or(body.len().max(1), <[u8]>::len) as i32;
    // Block = tables + chunk table (1 entry, stride 24).
    let block_len = tables_len + 4 + 24;
    let enc_len = block_len.div_ceil(16) * 16;
    let chunk_off = (name_offset as usize + enc_len + GARBAGE as usize) as i64;
    let comp_size = chunk.as_ref().map_or(unc_size, |c| c.len() as i32);

    let mut block = name_bytes;
    block.extend_from_slice(imports);
    block.extend_from_slice(&exports(depends));
    block.extend_from_slice(&1i32.to_le_bytes());
    block.extend_from_slice(&(depends as i64).to_le_bytes());
    block.extend_from_slice(&unc_size.to_le_bytes());
    block.extend_from_slice(&(if chunk.is_some() { chunk_off } else { 0 }).to_le_bytes());
    block.extend_from_slice(&comp_size.to_le_bytes());
    let enc = encrypt_ecb(key, &block);
    let total = name_offset + enc.len() as i32 + GARBAGE;

    let c = Counts {
        names: names.len(),
        name_offset,
        exports: n_exports,
        export_offset: if n_exports > 0 { export_offset } else { depends },
        imports: n_imports,
        import_offset: if n_imports > 0 { import_offset } else { depends },
        depends,
        total,
        chunks_rel: tables_len as i32,
    };
    let mut file = summary(&c);
    file.extend_from_slice(&enc);
    file.extend(std::iter::repeat(0u8).take(GARBAGE as usize));
    match chunk {
        Some(ch) => file.extend_from_slice(&ch),
        None => file.extend_from_slice(body),
    }
    file
}

/// A package whose encrypted name table holds `names` (no imports/exports).
pub fn fake_package(names: &[&str], key: &Key, body: &[u8]) -> Vec<u8> {
    build(names, &[], 0, 0, |_| vec![], key, None, body)
}

/// Solid-colour DXT1 data for a `w`×`h` texture (RGB565 colour).
pub fn dxt1_solid(w: u32, h: u32, rgb565: u16) -> Vec<u8> {
    let blocks = (w.div_ceil(4).max(1) * h.div_ceil(4).max(1)) as usize;
    let mut out = Vec::with_capacity(blocks * 8);
    for _ in 0..blocks {
        out.extend_from_slice(&rgb565.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // every pixel = colour 0
    }
    out
}

/// A thumbnail package: one Texture2D export named `texture`, DXT1,
/// `w`×`h` with one smaller mip, stored in a zlib chunk like the game does.
pub fn fake_texture_package(texture: &str, key: &Key, w: u32, h: u32, rgb565: u16) -> Vec<u8> {
    let names = ["None", "Core", "Class", "Texture2D", texture, "SizeX", "SizeY", "IntProperty", "Format", "ByteProperty", "EPixelFormat", "PF_DXT1", "LODGroup"];
    let idx = |n: &str| names.iter().position(|x| *x == n).unwrap() as i32;
    let mut import = Vec::new();
    for v in [idx("Core"), 0, idx("Class"), 0, 0, idx("Texture2D"), 0] {
        import.extend_from_slice(&v.to_le_bytes());
    }

    // Serialized Texture2D, as it sits at `base` in the unpacked package.
    let object = |base: i32| {
        let mut d = Vec::new();
        let tag = |d: &mut Vec<u8>, name: &str, ty: &str, size: i32| {
            for v in [idx(name), 0, idx(ty), 0, size, 0] {
                d.extend_from_slice(&v.to_le_bytes());
            }
        };
        d.extend_from_slice(&(-1i32).to_le_bytes()); // net index
        tag(&mut d, "SizeX", "IntProperty", 4);
        d.extend_from_slice(&(w as i32).to_le_bytes());
        tag(&mut d, "SizeY", "IntProperty", 4);
        d.extend_from_slice(&(h as i32).to_le_bytes());
        tag(&mut d, "Format", "ByteProperty", 8);
        d.extend_from_slice(&idx("EPixelFormat").to_le_bytes());
        d.extend_from_slice(&0i32.to_le_bytes());
        d.extend_from_slice(&idx("PF_DXT1").to_le_bytes());
        d.extend_from_slice(&0i32.to_le_bytes());
        d.extend_from_slice(&idx("None").to_le_bytes());
        d.extend_from_slice(&0i32.to_le_bytes());
        // Source art: empty bulk data.
        for v in [0x20i32, 0, 0, -1] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&2i32.to_le_bytes()); // mip count
        for level in 0..2 {
            let (mw, mh) = ((w >> level).max(1), (h >> level).max(1));
            let px = dxt1_solid(mw, mh, rgb565);
            let data_at = base + d.len() as i32 + 16;
            for v in [0i32, px.len() as i32, px.len() as i32, data_at] {
                d.extend_from_slice(&v.to_le_bytes());
            }
            d.extend_from_slice(&px);
            d.extend_from_slice(&(mw as i32).to_le_bytes());
            d.extend_from_slice(&(mh as i32).to_le_bytes());
        }
        d.extend_from_slice(&[0u8; 16]); // texture file cache guid
        d
    };
    let size = object(0).len() as i32;
    let export = |depends: i32| {
        let mut e = Vec::new();
        for v in [-1i32, 0, 0, idx(texture), 0, 0, 0, 0, size] {
            e.extend_from_slice(&v.to_le_bytes());
        }
        e.extend_from_slice(&(depends as i64).to_le_bytes()); // serial offset
        e.extend_from_slice(&0i32.to_le_bytes()); // export flags
        e.extend_from_slice(&0i32.to_le_bytes()); // net objects
        e.extend_from_slice(&[0u8; 16]);
        e.extend_from_slice(&0i32.to_le_bytes()); // package flags
        e
    };
    // The payload offset is only known once the tables are laid out.
    let names_ref: Vec<&str> = names.to_vec();
    let first = build(&names_ref, &import, 1, 1, export, key, Some(&object(0)), &[]);
    let (summary_depends, _) = {
        let (s, _) = crate::upk::parser::parse_prefix(&first).unwrap();
        (s.depends_offset, ())
    };
    build(&names_ref, &import, 1, 1, export, key, Some(&object(summary_depends)), &[])
}
