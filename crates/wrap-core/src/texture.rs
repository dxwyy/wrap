// Wrap — GPL-3.0-only.
//! Puts a picture of the user's choice into a texture of a game package.
//!
//! Large textures keep their biggest mip levels in a shared texture cache
//! (`Textures*.tfc`) that Wrap never writes. So the new picture is stored
//! whole inside the package: every mip level inline, and the texture no
//! longer points to the cache. DXT1 (the ball) and DXT5 (the boost gauge)
//! textures are handled.

use crate::thumbs::{Format, Image};
use crate::upk::crypto::KeyRing;
use crate::upk::edit::EditPackage;
use crate::upk::file_stem;
use crate::upk::package::Package;
use crate::{Error, Result};
use std::borrow::Cow;

/// Largest picture accepted, per side.
pub const MAX_SIDE: u32 = 8192;

const BULK_SEPARATE_FILE: u32 = 0x1;
const BULK_INLINE: u32 = 0x1_0000;

fn i32_at(d: &[u8], o: usize) -> Option<i32> {
    d.get(o..o + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()))
}
fn put_i32(d: &mut [u8], o: usize, v: i32) {
    d[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

// ------------------------------------------------------------- pictures --

/// Decodes the base64 picture sent by the page.
pub fn from_base64(text: &str) -> Result<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(text).map_err(|e| Error::msg(format!("Image illisible : {e}")))
}

/// Reads a PNG file into RGBA pixels.
pub fn read_png(bytes: &[u8]) -> Result<Image> {
    let bad = |e: &dyn std::fmt::Display| Error::msg(format!("Image illisible : {e}"));
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| bad(&e))?;
    let (w, h) = (reader.info().width, reader.info().height);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(Error::msg(format!("Image trop grande ({w}×{h}) : {MAX_SIDE}×{MAX_SIDE} au maximum.")));
    }
    let mut buf = vec![0; reader.output_buffer_size().ok_or_else(|| bad(&"taille inconnue"))?];
    let frame = reader.next_frame(&mut buf).map_err(|e| bad(&e))?;
    let px = &buf[..frame.buffer_size()];
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => {
            buf.truncate(frame.buffer_size());
            buf
        }
        png::ColorType::Rgb => px.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => px.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err(bad(&"palette non prise en charge")),
    };
    Ok(Image { width: w, height: h, rgba })
}

/// Bilinear resize.
pub fn resize(img: &Image, w: u32, h: u32) -> Cow<'_, Image> {
    if (img.width, img.height) == (w, h) {
        return Cow::Borrowed(img);
    }
    let (sw, sh) = (img.width as f32, img.height as f32);
    let px = |x: u32, y: u32, c: usize| img.rgba[((y * img.width + x) * 4) as usize + c] as f32;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let fy = ((y as f32 + 0.5) * sh / h as f32 - 0.5).clamp(0.0, sh - 1.0);
        let (y0, ty) = (fy.floor() as u32, fy.fract());
        let y1 = (y0 + 1).min(img.height - 1);
        for x in 0..w {
            let fx = ((x as f32 + 0.5) * sw / w as f32 - 0.5).clamp(0.0, sw - 1.0);
            let (x0, tx) = (fx.floor() as u32, fx.fract());
            let x1 = (x0 + 1).min(img.width - 1);
            for c in 0..4 {
                let top = px(x0, y0, c) * (1.0 - tx) + px(x1, y0, c) * tx;
                let bottom = px(x0, y1, c) * (1.0 - tx) + px(x1, y1, c) * tx;
                rgba.push((top * (1.0 - ty) + bottom * ty).round() as u8);
            }
        }
    }
    Cow::Owned(Image { width: w, height: h, rgba })
}

/// Next mip level: average of each 2×2 square.
fn half(img: &Image) -> Image {
    let (w, h) = ((img.width / 2).max(1), (img.height / 2).max(1));
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            for c in 0..4 {
                let mut sum = 0u32;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (sx, sy) = ((2 * x + dx).min(img.width - 1), (2 * y + dy).min(img.height - 1));
                    sum += img.rgba[((sy * img.width + sx) * 4) as usize + c] as u32;
                }
                rgba.push(((sum + 2) / 4) as u8);
            }
        }
    }
    Image { width: w, height: h, rgba }
}

// ------------------------------------------------------------------- DXT --

fn to565(c: [f32; 3]) -> u16 {
    let r = (c[0].clamp(0.0, 255.0) * 31.0 / 255.0).round() as u16;
    let g = (c[1].clamp(0.0, 255.0) * 63.0 / 255.0).round() as u16;
    let b = (c[2].clamp(0.0, 255.0) * 31.0 / 255.0).round() as u16;
    (r << 11) | (g << 5) | b
}

fn from565(c: u16) -> [f32; 3] {
    let (r, g, b) = ((c >> 11) & 31, (c >> 5) & 63, c & 31);
    [(r * 255 / 31) as f32, (g * 255 / 63) as f32, (b * 255 / 31) as f32]
}

/// One 4×4 block: end points from the colour range, slightly inset, then
/// the nearest of the four palette colours for each pixel.
fn dxt1_block(px: &[[f32; 3]; 16]) -> [u8; 8] {
    let mut lo = [255f32; 3];
    let mut hi = [0f32; 3];
    for p in px {
        for c in 0..3 {
            lo[c] = lo[c].min(p[c]);
            hi[c] = hi[c].max(p[c]);
        }
    }
    let inset: [f32; 3] = std::array::from_fn(|c| (hi[c] - lo[c]) / 16.0);
    let mut a = to565(std::array::from_fn(|c| hi[c] - inset[c]));
    let mut b = to565(std::array::from_fn(|c| lo[c] + inset[c]));
    if a < b {
        std::mem::swap(&mut a, &mut b);
    }
    let mut out = [0u8; 8];
    out[0..2].copy_from_slice(&a.to_le_bytes());
    out[2..4].copy_from_slice(&b.to_le_bytes());
    if a == b {
        return out; // one colour: every index 0
    }
    let (ca, cb) = (from565(a), from565(b));
    let palette = [ca, cb, std::array::from_fn(|c| (2.0 * ca[c] + cb[c]) / 3.0), std::array::from_fn(|c| (ca[c] + 2.0 * cb[c]) / 3.0)];
    let mut bits = 0u32;
    for (i, p) in px.iter().enumerate() {
        let dist = |q: &[f32; 3]| (0..3).map(|c| (p[c] - q[c]).powi(2)).sum::<f32>();
        let best = (0..4).min_by(|&x, &y| dist(&palette[x]).total_cmp(&dist(&palette[y]))).unwrap();
        bits |= (best as u32) << (2 * i);
    }
    out[4..8].copy_from_slice(&bits.to_le_bytes());
    out
}

/// The alpha half of a DXT5 block: the two extremes, then for each pixel the
/// nearest of the eight steps between them.
fn dxt5_alpha(a: &[u8; 16]) -> [u8; 8] {
    let (hi, lo) = (*a.iter().max().unwrap(), *a.iter().min().unwrap());
    let mut out = [0u8; 8];
    (out[0], out[1]) = (hi, lo);
    if hi > lo {
        let mut bits = 0u64;
        for (i, &v) in a.iter().enumerate() {
            let step = ((hi - v) as u32 * 14 + (hi - lo) as u32) / (2 * (hi - lo) as u32); // 0 = hi … 7 = lo
            let index = match step {
                0 => 0,
                7 => 1,
                s => s + 1,
            };
            bits |= (index as u64) << (3 * i);
        }
        out[2..8].copy_from_slice(&bits.to_le_bytes()[..6]);
    }
    out
}

/// DXT1 or DXT5 data for a picture; sides below 4 are padded to one block.
fn encode(img: &Image, format: Format) -> Vec<u8> {
    let (bw, bh) = (img.width.div_ceil(4), img.height.div_ceil(4));
    let mut out = Vec::with_capacity(format.data_size(img.width, img.height));
    for by in 0..bh {
        for bx in 0..bw {
            let at: [usize; 16] = std::array::from_fn(|i| {
                let x = (bx * 4 + i as u32 % 4).min(img.width - 1);
                let y = (by * 4 + i as u32 / 4).min(img.height - 1);
                ((y * img.width + x) * 4) as usize
            });
            if format == Format::Dxt5 {
                out.extend_from_slice(&dxt5_alpha(&at.map(|o| img.rgba[o + 3])));
            }
            out.extend_from_slice(&dxt1_block(&at.map(|o| [img.rgba[o] as f32, img.rgba[o + 1] as f32, img.rgba[o + 2] as f32])));
        }
    }
    out
}

// --------------------------------------------------------------- package --

/// One tagged property: name, type, offset of the value.
struct Tag {
    name: String,
    ty: String,
    at: usize,
}

/// Top-level properties of an export, and where the list ends.
fn tags(names: &[String], d: &[u8]) -> Option<(Vec<Tag>, usize)> {
    let name = |i: i32| names.get(usize::try_from(i).ok()?).cloned();
    let mut p = 4; // net index
    let mut out = Vec::new();
    for _ in 0..512 {
        let n = name(i32_at(d, p)?)?;
        p += 8;
        if n == "None" {
            return Some((out, p));
        }
        let ty = name(i32_at(d, p)?)?;
        let size = usize::try_from(i32_at(d, p + 8)?).ok()?;
        p += 16;
        match ty.as_str() {
            "StructProperty" | "ByteProperty" => p += 8,
            "BoolProperty" => {
                out.push(Tag { name: n, ty, at: p });
                p += 1;
                continue;
            }
            _ => {}
        }
        out.push(Tag { name: n, ty, at: p });
        p += size;
    }
    None
}

/// Replaces the picture of texture `export` in a package with `img`
/// (resized to the texture's size). Returns the new file.
pub fn replace_texture(file: &[u8], package: &str, export: &str, img: &Image, keys: &KeyRing) -> Result<Vec<u8>> {
    let first = keys.for_package(&file_stem(package));
    let mut pkg = first
        .and_then(|k| EditPackage::open(file, &[k]).ok())
        .map(Ok)
        .unwrap_or_else(|| EditPackage::open(file, &keys.all))
        .map_err(|e| Error::msg(format!("{package}: {e}")))?;
    let names: Vec<String> = pkg.names.iter().map(|n| n.text.clone()).collect();
    let i = (0..pkg.exports.len())
        .find(|&i| pkg.object_name(pkg.exports[i].class) == "Texture2D" && pkg.name(pkg.exports[i].name).eq_ignore_ascii_case(export))
        .ok_or_else(|| Error::msg(format!("Texture {export} introuvable dans {package}.")))?;
    let none = pkg.name_index("None");
    let unreadable = || Error::msg(format!("Texture {export} : format non pris en charge."));

    let mut d = pkg.exports[i].data.to_vec();
    let (tags, end) = tags(&names, &d).ok_or_else(unreadable)?;
    let int = |n: &str| tags.iter().find(|t| t.name == n && t.ty == "IntProperty").and_then(|t| i32_at(&d, t.at));
    let (w0, h0) = (int("SizeX").ok_or_else(unreadable)? as u32, int("SizeY").ok_or_else(unreadable)? as u32);
    let format = tags.iter().find(|t| t.name == "Format").and_then(|t| i32_at(&d, t.at)).and_then(|n| names.get(n as usize));
    let format = match format.map(String::as_str) {
        Some("PF_DXT1") => Format::Dxt1,
        Some("PF_DXT5") => Format::Dxt5,
        _ => return Err(unreadable()),
    };
    // The picture now lives in the package, not in the texture cache.
    for t in &tags {
        match (t.name.as_str(), t.ty.as_str()) {
            ("TextureFileCacheName", "NameProperty") => {
                put_i32(&mut d, t.at, none);
                put_i32(&mut d, t.at + 4, 0);
            }
            ("FirstResourceMemMip", "IntProperty") => put_i32(&mut d, t.at, 0),
            _ => {}
        }
    }

    // Native part: source art (empty), mip count, then each mip.
    let mut p = end;
    let src_flags = i32_at(&d, p).ok_or_else(unreadable)? as u32;
    let src_disk = i32_at(&d, p + 8).ok_or_else(unreadable)?;
    if src_flags & BULK_SEPARATE_FILE != 0 || src_disk != 0 {
        return Err(unreadable());
    }
    p += 12;
    let count = i32_at(&d, p).filter(|n| (1..=16).contains(n)).ok_or_else(unreadable)? as usize;
    p += 4;
    let mut out = d[..p].to_vec();
    let mut level = resize(img, w0, h0);
    for _ in 0..count {
        let flags = i32_at(&d, p).ok_or_else(unreadable)? as u32;
        let disk = i32_at(&d, p + 8).ok_or_else(unreadable)?;
        // Mips in the cache file carry an 8-byte offset into it; inline ones none.
        let header = if flags & BULK_SEPARATE_FILE != 0 { 20 } else { 12 };
        let data_len = if flags & BULK_SEPARATE_FILE != 0 { 0 } else { usize::try_from(disk).map_err(|_| unreadable())? };
        let after = p + header + data_len;
        let (w, h) = (i32_at(&d, after).ok_or_else(unreadable)? as u32, i32_at(&d, after + 4).ok_or_else(unreadable)? as u32);
        // Smallest level at least this big (tiny mips are stored as 4×4).
        while level.width / 2 >= w.max(1) && level.height / 2 >= h.max(1) && (level.width > 1 || level.height > 1) {
            level = Cow::Owned(half(&level));
        }
        let data = encode(&resize(&level, w.max(1), h.max(1)), format);
        for v in [BULK_INLINE as i32, data.len() as i32, data.len() as i32] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&data);
        out.extend_from_slice(&d[after..after + 8]);
        p = after + 8;
    }
    out.extend_from_slice(&d[p..]);
    pkg.exports[i].data = out.into();

    let bytes = pkg.write().map_err(|e| Error::msg(e.to_string()))?;
    drop(pkg);
    Package::open(&bytes, package, keys)?;
    Ok(bytes)
}

/// A picture resized without losing detail on the way down.
pub(crate) fn fit(mut img: Image, w: u32, h: u32) -> Image {
    while img.width / 2 >= w && img.height / 2 >= h && (img.width > w || img.height > h) {
        img = half(&img);
    }
    match resize(&img, w, h) {
        Cow::Borrowed(_) => img,
        Cow::Owned(small) => small,
    }
}

/// Data of a new DXT5 texture showing `img`, every mip level inline, made on
/// the model of another texture's data. `none` and `dxt5` are the package's
/// numbers for those names. `None` when the model is not understood.
pub(crate) fn new_texture(names: &[String], model: &[u8], img: &Image, none: i32, dxt5: i32) -> Option<Vec<u8>> {
    let mut d = model.to_vec();
    let (tags, end) = tags(names, &d)?;
    let levels = img.width.max(img.height).ilog2() as i32 + 1;
    let mut sized = 0;
    for t in &tags {
        match (t.name.as_str(), t.ty.as_str()) {
            ("SizeX" | "SizeY", "IntProperty") => {
                put_i32(&mut d, t.at, if t.name == "SizeX" { img.width } else { img.height } as i32);
                sized += 1;
            }
            ("OriginalSizeX", "IntProperty") => put_i32(&mut d, t.at, img.width as i32),
            ("OriginalSizeY", "IntProperty") => put_i32(&mut d, t.at, img.height as i32),
            ("MipTailBaseIdx", "IntProperty") => put_i32(&mut d, t.at, levels - 1),
            ("FirstResourceMemMip", "IntProperty") => put_i32(&mut d, t.at, 0),
            ("TextureFileCacheName", "NameProperty") | ("Format", "ByteProperty") => {
                put_i32(&mut d, t.at, if t.name == "Format" { dxt5 } else { none });
                put_i32(&mut d, t.at + 4, 0);
                sized += (t.name == "Format") as i32;
            }
            _ => {}
        }
    }
    // Source art (empty) then the model's mips, stepped over to find what follows.
    if sized != 3 || i32_at(&d, end + 8)? != 0 {
        return None;
    }
    let mut p = end + 16;
    for _ in 0..usize::try_from(i32_at(&d, end + 12)?).ok().filter(|n| (1..=16).contains(n))? {
        let separate = i32_at(&d, p)? as u32 & BULK_SEPARATE_FILE != 0;
        p += if separate { 20 } else { 12 + usize::try_from(i32_at(&d, p + 8)?).ok()? } + 8;
    }
    let tail = d.get(p..)?.to_vec();
    d.truncate(end + 12);
    d.extend_from_slice(&levels.to_le_bytes());
    let mut level = Cow::Borrowed(img);
    for k in 0..levels as u32 {
        // The smallest levels are stored as one 4×4 block.
        let (w, h) = ((img.width >> k).max(4), (img.height >> k).max(4));
        if k > 0 {
            level = Cow::Owned(half(&level));
        }
        let data = encode(&resize(&level, w, h), Format::Dxt5);
        for v in [BULK_INLINE as i32, data.len() as i32, data.len() as i32] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&data);
        for v in [w as i32, h as i32] {
            d.extend_from_slice(&v.to_le_bytes());
        }
    }
    d.extend_from_slice(&tail);
    Some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dxt1_keeps_flat_colours() {
        let img = Image { width: 8, height: 4, rgba: [255, 0, 0, 255].repeat(32) };
        let back = crate::thumbs::decode(crate::thumbs::Format::Dxt1, 8, 4, &encode(&img, Format::Dxt1)).unwrap();
        assert_eq!(&back.rgba[0..3], &[255, 0, 0]);
        assert_eq!(back.rgba.len(), 8 * 4 * 4);
    }

    #[test]
    fn dxt5_keeps_alpha() {
        let img = Image { width: 4, height: 4, rgba: (0..16).flat_map(|i| [40, 80, 120, i * 17]).collect() };
        let back = crate::thumbs::decode(Format::Dxt5, 4, 4, &encode(&img, Format::Dxt5)).unwrap();
        for (a, b) in img.rgba.chunks(4).zip(back.rgba.chunks(4)) {
            assert!(a[3].abs_diff(b[3]) <= 19, "{a:?} {b:?}");
        }
        assert_eq!((back.rgba[3], back.rgba[63]), (0, 255));
    }

    #[test]
    fn logo_stays_inside_the_dial() {
        let back = Image { width: 256, height: 256, rgba: [0, 0, 0, 100].repeat(256 * 256) };
        let at = |img: &Image, x: usize, y: usize| <[u8; 4]>::try_from(&img.rgba[(y * 256 + x) * 4..][..4]).unwrap();
        // A full picture fills the circle and nothing else.
        let photo = Image { width: 600, height: 300, rgba: [255, 0, 0, 255].repeat(600 * 300) };
        let full = gauge_background(&back, &photo);
        assert!(at(&full, 128, 128)[0] > 200 && at(&full, 128, 58)[0] > 200);
        assert_eq!([at(&full, 128, 50), at(&full, 60, 60)], [[0, 0, 0, 100]; 2]);
        // A logo with transparency is shown whole, its clear parts too.
        let mut logo = photo.clone();
        logo.rgba[..600 * 150 * 4].fill(0);
        let part = gauge_background(&back, &logo);
        assert_eq!(at(&part, 128, 110), [0, 0, 0, 100]);
        assert!(at(&part, 128, 145)[0] > 200);
    }

    #[test]
    fn bar_takes_the_colour_and_keeps_white_lines() {
        let bar = Image { width: 3, height: 1, rgba: vec![255, 128, 0, 200, 255, 255, 255, 255, 0, 0, 0, 0] };
        let blue = recolor_bar(&bar, [0, 100, 255]);
        assert_eq!(&blue.rgba[..4], &[0, 100, 255, 200]);
        assert_eq!(&blue.rgba[4..], &bar.rgba[4..]);
    }

    #[test]
    fn texture_pack_reads_its_diffuse_and_stays_in_its_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let pack = tmp.path().join("udg");
        std::fs::create_dir(&pack).unwrap();
        std::fs::write(pack.join("texture-00.png"), b"png bytes").unwrap();
        std::fs::write(pack.join("item.json"), r#"{"UDG":{"Group":"","Params":{"Diffuse":"texture-00.png"}}}"#).unwrap();
        let (png, name) = load_skin(&pack.join("item.json")).unwrap();
        assert_eq!((png.as_slice(), name.as_str()), (&b"png bytes"[..], "udg"));
        std::fs::write(pack.join("item.json"), r#"{"P":{"Diffuse":"../secret.png"}}"#).unwrap();
        assert!(load_skin(&pack.join("item.json")).is_err());
    }

    #[test]
    fn mips_halve_down_to_one_pixel() {
        let mut img = Image { width: 4, height: 4, rgba: vec![200; 64] };
        for _ in 0..3 {
            img = half(&img);
        }
        assert_eq!((img.width, img.height, img.rgba[0]), (1, 1, 200));
    }
}

// ----------------------------------------------------------- boost gauge --

/// The gauge's empty middle, inside the dial, in a 256-pixel-wide background.
const DIAL_RADIUS: f32 = 74.0;

/// Draws `logo` on the gauge's own background, inside the dial. A logo with
/// transparency is shown whole; a full picture fills the circle. It is let
/// through a little, so that the boost number stays readable over it.
pub fn gauge_background(back: &Image, logo: &Image) -> Image {
    const OPACITY: f32 = 0.85;
    let radius = DIAL_RADIUS * back.width as f32 / 256.0;
    let (cx, cy) = (back.width as f32 / 2.0, back.height as f32 / 2.0);
    // Colours weighted by their alpha, so clear pixels leave no dark edge.
    let mut logo = logo.clone();
    let clear = logo.rgba.chunks_exact(4).any(|p| p[3] < 250);
    for p in logo.rgba.chunks_exact_mut(4) {
        for c in 0..3 {
            p[c] = (p[c] as u32 * p[3] as u32 / 255) as u8;
        }
    }
    let (w, h) = (logo.width as f32, logo.height as f32);
    // Farthest visible pixel from the middle: a round logo reaches the dial.
    let reach = || {
        let seen = logo.rgba.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 8);
        seen.map(|(i, _)| ((i as u32 % logo.width) as f32 + 0.5 - w / 2.0).hypot((i as u32 / logo.width) as f32 + 0.5 - h / 2.0)).fold(1.0, f32::max)
    };
    let scale = radius / if clear { reach() } else { w.min(h) / 2.0 };
    let (w, h) = ((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32);
    while logo.width / 2 >= w && logo.height / 2 >= h {
        logo = half(&logo);
    }
    let logo = resize(&logo, w, h);
    let (left, top) = ((cx - w as f32 / 2.0).round() as i32, (cy - h as f32 / 2.0).round() as i32);

    let mut out = back.clone();
    for y in 0..back.height {
        for x in 0..back.width {
            let (lx, ly) = (x as i32 - left, y as i32 - top);
            let inside = (radius - (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) + 0.5).clamp(0.0, 1.0);
            if inside == 0.0 || lx < 0 || ly < 0 || lx >= w as i32 || ly >= h as i32 {
                continue;
            }
            let s = ((ly as u32 * w + lx as u32) * 4) as usize;
            let d = ((y * back.width + x) * 4) as usize;
            let k = OPACITY * inside;
            let (over, under) = (logo.rgba[s + 3] as f32 / 255.0 * k, back.rgba[d + 3] as f32 / 255.0);
            let alpha = over + under * (1.0 - over);
            if alpha == 0.0 {
                continue;
            }
            for c in 0..3 {
                let v = logo.rgba[s + c] as f32 * k + back.rgba[d + c] as f32 * under * (1.0 - over);
                out.rgba[d + c] = (v / alpha).round() as u8;
            }
            out.rgba[d + 3] = (alpha * 255.0).round() as u8;
        }
    }
    out
}

/// The boost bar in another colour. Its orange-to-yellow shading becomes a
/// shading of `color`; its white lines stay white.
pub fn recolor_bar(bar: &Image, color: [u8; 3]) -> Image {
    let mut out = bar.clone();
    for p in out.rgba.chunks_exact_mut(4) {
        let [r, g, b] = [p[0], p[1], p[2]].map(|v| v as f32 / 255.0);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        if hi == 0.0 {
            continue;
        }
        let colored = (hi - lo) / hi;
        let light = 0.35 * (g / hi - 0.5).clamp(0.0, 0.5) * 2.0; // yellow end: lighter
        for c in 0..3 {
            let own = color[c] as f32 / 255.0;
            let shade = own + (1.0 - own) * light;
            p[c] = ((1.0 + (shade - 1.0) * colored) * hi * 255.0).round() as u8;
        }
    }
    out
}

/// A copy small enough to show in the app, as a PNG.
pub fn preview_png(img: &Image) -> Result<Vec<u8>> {
    let mut img = Cow::Borrowed(img);
    while img.width.max(img.height) > 1024 {
        img = Cow::Owned(half(&img));
    }
    crate::thumbs::encode_png(&img)
}

// ------------------------------------------------------------ ball skins --

/// Largest skin file read, in bytes.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// Reads a ball skin chosen by the user: a PNG, or the `item.json` of a
/// custom texture pack (as made for BakkesMod), whose `Diffuse` entry names
/// a PNG next to it. Returns the PNG bytes and a name to show.
pub fn load_skin(path: &std::path::Path) -> Result<(Vec<u8>, String)> {
    let read = |p: &std::path::Path| -> Result<Vec<u8>> {
        if std::fs::metadata(p)?.len() > MAX_FILE {
            return Err(Error::msg("Fichier trop gros pour une texture."));
        }
        Ok(std::fs::read(p)?)
    };
    let stem = |p: &std::path::Path| p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Skin".into());
    let is_json = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if !is_json {
        return Ok((read(path)?, stem(path)));
    }
    let json: serde_json::Value = serde_json::from_slice(&read(path)?).map_err(|e| Error::msg(format!("item.json illisible : {e}")))?;
    let diffuse = find_diffuse(&json).ok_or_else(|| Error::msg("Ce fichier ne donne pas de texture « Diffuse »."))?;
    // Only a file right next to item.json: no other folder.
    let leaf = std::path::Path::new(&diffuse);
    if leaf.components().count() != 1 || leaf.file_name().is_none() {
        return Err(Error::msg("La texture doit être dans le même dossier que item.json."));
    }
    let dir = path.parent().unwrap_or(std::path::Path::new("."));
    let png = read(&dir.join(leaf))?;
    let name = dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| stem(leaf));
    Ok((png, name))
}

fn find_diffuse(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::Object(m) => m
            .iter()
            .find(|(k, v)| k.eq_ignore_ascii_case("Diffuse") && v.is_string())
            .and_then(|(_, v)| v.as_str().map(String::from))
            .or_else(|| m.values().find_map(find_diffuse)),
        _ => None,
    }
}
