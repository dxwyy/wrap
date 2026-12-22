// Wrap — GPL-3.0-only.
//! Item pictures, read from the player's own install.
//!
//! The game keeps each item's catalogue picture in a small package next to
//! the item (`Body_Octane_T_SF.upk` holds the texture `Body_Octane_T`).
//! Wrap opens it read-only, decodes the texture and caches a PNG in its own
//! data folder. No picture ever ships with Wrap or comes from the network,
//! and the game folder is never written to here.

use crate::guard::GameDir;
use crate::upk::crypto::KeyRing;
use crate::upk::package::{Export, Package};
use crate::upk::{compression, file_stem, package_base};
use crate::{write_atomic, Error, Item, Result};
use std::path::PathBuf;
use std::sync::Arc;

/// Pixel formats Wrap can decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Dxt1,
    Dxt3,
    Dxt5,
    Bgra8,
    G8,
}

impl Format {
    fn from_name(n: &str) -> Option<Self> {
        Some(match n.to_ascii_uppercase().as_str() {
            "PF_DXT1" => Format::Dxt1,
            "PF_DXT3" => Format::Dxt3,
            "PF_DXT5" => Format::Dxt5,
            "PF_A8R8G8B8" => Format::Bgra8,
            "PF_G8" => Format::G8,
            _ => return None,
        })
    }

    /// Value of the EPixelFormat enum, for packages that store it as a byte.
    fn from_index(i: u8) -> Option<Self> {
        Some(match i {
            2 => Format::Bgra8,
            3 => Format::G8,
            5 => Format::Dxt1,
            6 => Format::Dxt3,
            7 => Format::Dxt5,
            _ => return None,
        })
    }

    pub fn data_size(self, w: u32, h: u32) -> usize {
        let blocks = (w.div_ceil(4).max(1) * h.div_ceil(4).max(1)) as usize;
        match self {
            Format::Dxt1 => blocks * 8,
            Format::Dxt3 | Format::Dxt5 => blocks * 16,
            Format::Bgra8 => (w * h * 4) as usize,
            Format::G8 => (w * h) as usize,
        }
    }
}

/// A decoded picture, RGBA8.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

// ------------------------------------------------------------ properties --

#[derive(Default, Debug)]
struct TexProps {
    size_x: Option<u32>,
    size_y: Option<u32>,
    format: Option<Format>,
}

const PROP_TYPES: [&str; 11] = [
    "IntProperty", "FloatProperty", "BoolProperty", "ByteProperty", "NameProperty", "StrProperty",
    "ObjectProperty", "StructProperty", "ArrayProperty", "ComponentProperty", "ClassProperty",
];

fn i32_at(d: &[u8], o: usize) -> Option<i32> {
    d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()))
}

/// Reads the tagged property list that starts at `p`. Returns the
/// properties that matter and the offset right after the closing "None".
fn read_props(pkg: &Package, d: &[u8], mut p: usize) -> Option<(TexProps, usize)> {
    let valid = |i: i32| i >= 0 && (i as usize) < pkg.names.len();
    let mut props = TexProps::default();
    for _ in 0..512 {
        let name_idx = i32_at(d, p)?;
        if !valid(name_idx) {
            return None;
        }
        let name = pkg.name(name_idx);
        p += 8;
        if name.eq_ignore_ascii_case("None") {
            return Some((props, p));
        }
        let ty = i32_at(d, p).filter(|i| valid(*i)).map(|i| pkg.name(i))?;
        if !PROP_TYPES.contains(&ty) {
            return None;
        }
        let size = usize::try_from(i32_at(d, p + 8)?).ok()?;
        p += 16;
        match ty {
            "StructProperty" => p += 8,
            "BoolProperty" => {
                p += 1;
                continue;
            }
            "ByteProperty" => p += 8, // enum name
            _ => {}
        }
        let value = d.get(p..p + size)?;
        match (name, ty) {
            ("SizeX", "IntProperty") => props.size_x = i32_at(value, 0).map(|v| v as u32),
            ("SizeY", "IntProperty") => props.size_y = i32_at(value, 0).map(|v| v as u32),
            ("Format", "ByteProperty") => {
                props.format = match size {
                    8 => i32_at(value, 0).filter(|i| valid(*i)).and_then(|i| Format::from_name(pkg.name(i))),
                    1 => Format::from_index(value[0]),
                    _ => None,
                }
            }
            _ => {}
        }
        p += size;
    }
    None
}

// ------------------------------------------------------------------ mips --

const BULK_SEPARATE_FILE: u32 = 0x1;
const BULK_ZLIB: u32 = 0x2;
const BULK_OTHER_CODECS: u32 = 0x10 | 0x80 | 0x100 | 0x1000;

struct Mip {
    w: u32,
    h: u32,
    format: Format,
    data: Vec<u8>,
}

/// Finds the mip levels stored inline after the properties. The layout
/// varies between engine builds (Rocket League adds a 0x10000 flag and drops
/// the file offset for inline data), so headers are recognised by content:
/// flags, element count, size on disk, an optional 4- or 8-byte offset, then
/// exactly one mip's worth of data followed by that mip's width and height.
/// Mips kept in a separate texture cache file (.tfc) are skipped.
fn find_mips(e: &Export, from: usize, w0: u32, h0: u32, format: Option<Format>) -> Vec<Mip> {
    let d = &e.data;
    let formats: Vec<Format> = match format {
        Some(f) => vec![f],
        None => vec![Format::Dxt1, Format::Dxt5, Format::Bgra8],
    };
    let mut out = Vec::new();
    let mut p = from;
    while p + 12 <= d.len() {
        let flags = u32::from_le_bytes(d[p..p + 4].try_into().unwrap());
        let count = i32_at(d, p + 4).unwrap_or(-1);
        let disk = i32_at(d, p + 8).unwrap_or(-1);
        let found = (|| {
            if flags & (BULK_SEPARATE_FILE | BULK_OTHER_CODECS) != 0 || flags & !0x0001_FFFF != 0 || count <= 0 || disk <= 0 {
                return None;
            }
            let (count, disk) = (count as usize, disk as usize);
            let zlib = flags & BULK_ZLIB != 0;
            if !zlib && count != disk {
                return None;
            }
            for level in 0..14 {
                let (w, h) = ((w0 >> level).max(1), (h0 >> level).max(1));
                for &f in &formats {
                    if f.data_size(w, h) != count {
                        continue;
                    }
                    for header in [12usize, 16, 20] {
                        let start = p + header;
                        let Some(payload) = d.get(start..start + disk) else { continue };
                        // The mip's own width and height follow its data.
                        if (i32_at(d, start + disk), i32_at(d, start + disk + 4)) != (Some(w as i32), Some(h as i32)) {
                            continue;
                        }
                        let data = if zlib { compression::decompress_chunk(payload).ok()? } else { payload.to_vec() };
                        if data.len() != count {
                            return None;
                        }
                        return Some((Mip { w, h, format: f, data }, start + disk + 8));
                    }
                }
            }
            None
        })();
        match found {
            Some((mip, next)) => {
                out.push(mip);
                p = next;
            }
            None => p += 1,
        }
    }
    out
}

// -------------------------------------------------------------- decoding --

fn rgb565(c: u16) -> [u8; 3] {
    let r = ((c >> 11) & 31) as u32;
    let g = ((c >> 5) & 63) as u32;
    let b = (c & 31) as u32;
    [(r * 255 / 31) as u8, (g * 255 / 63) as u8, (b * 255 / 31) as u8]
}

/// Colour part of a BC1/BC2/BC3 block: 16 RGBA pixels.
fn color_block(b: &[u8], force_four: bool) -> [[u8; 4]; 16] {
    let c0 = u16::from_le_bytes([b[0], b[1]]);
    let c1 = u16::from_le_bytes([b[2], b[3]]);
    let (p0, p1) = (rgb565(c0), rgb565(c1));
    let mix = |a: u8, b: u8, wa: u32, wb: u32| ((a as u32 * wa + b as u32 * wb) / (wa + wb)) as u8;
    let mut pal = [[0u8; 4]; 4];
    pal[0] = [p0[0], p0[1], p0[2], 255];
    pal[1] = [p1[0], p1[1], p1[2], 255];
    if c0 > c1 || force_four {
        for k in 0..3 {
            pal[2][k] = mix(p0[k], p1[k], 2, 1);
            pal[3][k] = mix(p0[k], p1[k], 1, 2);
        }
        pal[2][3] = 255;
        pal[3][3] = 255;
    } else {
        for k in 0..3 {
            pal[2][k] = mix(p0[k], p1[k], 1, 1);
        }
        pal[2][3] = 255;
        pal[3] = [0, 0, 0, 0];
    }
    let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    let mut px = [[0u8; 4]; 16];
    for (i, p) in px.iter_mut().enumerate() {
        *p = pal[((bits >> (2 * i)) & 3) as usize];
    }
    px
}

fn bc3_alpha(b: &[u8]) -> [u8; 16] {
    let (a0, a1) = (b[0] as u32, b[1] as u32);
    let mut pal = [0u8; 8];
    pal[0] = a0 as u8;
    pal[1] = a1 as u8;
    if a0 > a1 {
        for i in 1..7u32 {
            pal[i as usize + 1] = (((7 - i) * a0 + i * a1) / 7) as u8;
        }
    } else {
        for i in 1..5u32 {
            pal[i as usize + 1] = (((5 - i) * a0 + i * a1) / 5) as u8;
        }
        pal[6] = 0;
        pal[7] = 255;
    }
    let mut bits = 0u64;
    for (i, byte) in b[2..8].iter().enumerate() {
        bits |= (*byte as u64) << (8 * i);
    }
    let mut out = [0u8; 16];
    for (i, a) in out.iter_mut().enumerate() {
        *a = pal[((bits >> (3 * i)) & 7) as usize];
    }
    out
}

pub fn decode(format: Format, w: u32, h: u32, data: &[u8]) -> Option<Image> {
    if data.len() < format.data_size(w, h) || w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let mut put = |x: u32, y: u32, p: [u8; 4]| {
        if x < w && y < h {
            let i = ((y * w + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&p);
        }
    };
    match format {
        Format::Dxt1 | Format::Dxt3 | Format::Dxt5 => {
            let bs = if format == Format::Dxt1 { 8 } else { 16 };
            let (bw, bh) = (w.div_ceil(4).max(1), h.div_ceil(4).max(1));
            for by in 0..bh {
                for bx in 0..bw {
                    let o = ((by * bw + bx) as usize) * bs;
                    let blk = &data[o..o + bs];
                    let (alpha, color) = match format {
                        Format::Dxt1 => (None, color_block(blk, false)),
                        Format::Dxt3 => {
                            let mut a = [0u8; 16];
                            for (i, v) in a.iter_mut().enumerate() {
                                *v = ((blk[i / 2] >> (4 * (i % 2))) & 15) * 17;
                            }
                            (Some(a), color_block(&blk[8..], true))
                        }
                        _ => (Some(bc3_alpha(blk)), color_block(&blk[8..], true)),
                    };
                    for i in 0..16u32 {
                        let mut p = color[i as usize];
                        if let Some(a) = alpha {
                            p[3] = a[i as usize];
                        }
                        put(bx * 4 + i % 4, by * 4 + i / 4, p);
                    }
                }
            }
        }
        Format::Bgra8 => {
            for (i, px) in data.chunks_exact(4).take((w * h) as usize).enumerate() {
                put(i as u32 % w, i as u32 / w, [px[2], px[1], px[0], px[3]]);
            }
        }
        Format::G8 => {
            for (i, &g) in data.iter().take((w * h) as usize).enumerate() {
                put(i as u32 % w, i as u32 / w, [g, g, g, 255]);
            }
        }
    }
    Some(Image { width: w, height: h, rgba })
}

pub fn encode_png(img: &Image) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| Error::msg(e.to_string()))?;
        w.write_image_data(&img.rgba).map_err(|e| Error::msg(e.to_string()))?;
    }
    Ok(out)
}

/// Picture of a Texture2D export, at most `max` pixels wide when the
/// texture has smaller mips.
pub fn texture_image(pkg: &Package, e: &Export, max: u32) -> Option<Image> {
    for start in [4usize, 0, 8] {
        let Some((props, end)) = read_props(pkg, &e.data, start) else { continue };
        let (Some(w), Some(h)) = (props.size_x, props.size_y) else { continue };
        if w == 0 || h == 0 || w > 8192 || h > 8192 {
            continue;
        }
        let mips = find_mips(e, end, w, h, props.format);
        // Largest mip that fits, else the smallest one stored.
        let pick = mips.iter().filter(|m| m.w.max(m.h) <= max).max_by_key(|m| m.w * m.h).or_else(|| mips.iter().min_by_key(|m| m.w * m.h));
        if let Some(m) = pick {
            return decode(m.format, m.w, m.h, &m.data);
        }
    }
    None
}

/// Names of the thumbnail package and texture to try for an item.
pub fn candidates(item: &Item) -> Vec<(String, String)> {
    let base = package_base(&file_stem(&item.asset_package)).to_string();
    let mut out = Vec::new();
    for stem in [item.object_name.clone().unwrap_or_default(), base] {
        if !stem.is_empty() && !out.iter().any(|(p, _): &(String, String)| p.eq_ignore_ascii_case(&format!("{stem}_T"))) {
            out.push((format!("{stem}_T"), format!("{stem}_T")));
        }
    }
    out
}

/// Everything needed to read pictures without holding the Manager lock.
#[derive(Clone)]
pub struct Thumbs {
    pub game: GameDir,
    pub keys: Arc<KeyRing>,
    pub cache_dir: PathBuf,
}

pub const MAX_SIDE: u32 = 256;

/// `data:` URL for the UI (the page may only show local or data images).
pub fn data_url(png: &[u8]) -> String {
    use base64::Engine;
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

impl Thumbs {
    fn cache_path(&self, package: &str) -> PathBuf {
        let safe: String = package.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c.to_ascii_lowercase() } else { '_' }).collect();
        self.cache_dir.join(format!("{safe}.png"))
    }

    /// Path of the cached PNG of the item's picture, made on first use.
    pub fn file(&self, item: &Item) -> Option<PathBuf> {
        let cached = || candidates(item).into_iter().map(|(p, _)| self.cache_path(&p)).find(|c| c.is_file());
        cached().or_else(|| self.png(item).and_then(|_| cached()))
    }

    /// PNG bytes of the item's picture, or None if the game has none that
    /// Wrap can read.
    pub fn png(&self, item: &Item) -> Option<Vec<u8>> {
        for (package, texture) in candidates(item) {
            let cache = self.cache_path(&package);
            if let Ok(b) = std::fs::read(&cache) {
                return Some(b);
            }
            // Asked for by name: listing the game's 21,000 files for each
            // picture takes longer than reading it.
            let file = format!("{package}_SF.upk");
            let Ok(bytes) = self.game.read_file(&file) else { continue };
            let Ok(pkg) = Package::open(&bytes, &file, &self.keys) else { continue };
            let mut textures: Vec<&Export> = pkg.exports.iter().filter(|e| pkg.class_of(e) == "Texture2D").collect();
            // The texture named like the package first.
            textures.sort_by_key(|e| !pkg.name(e.name).eq_ignore_ascii_case(&texture));
            for e in textures {
                if let Some(img) = texture_image(&pkg, e, MAX_SIDE) {
                    let png = encode_png(&img).ok()?;
                    let _ = write_atomic(&cache, &png);
                    return Some(png);
                }
            }
        }
        None
    }
}
