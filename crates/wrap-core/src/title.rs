// Wrap — GPL-3.0-only.
//! Shows a text and a neon colour of the user's choice in place of one of
//! their titles.
//!
//! The server sends the title's text; the game's menus (Scaleform movies in
//! the packages) read it through a few small generated functions, the same in
//! every movie. Each of them is changed to return the user's text when it
//! would return the owned title; those that read its colours look at the text
//! first, the same way. The neon glow is the game's own: it draws one around
//! any title that has a glow colour. Nothing else in the movie changes.

use crate::upk::crypto::KeyRing;
use crate::upk::edit::EditPackage;
use crate::upk::file_stem;
use crate::upk::package::Package;
use crate::upk::props;
use crate::{Error, Result};

/// Packages whose movies show titles.
pub const PACKAGES: [&str; 13] = [
    "Startup", "GFxShell", "GFX_MainMenu", "GFx_GarageMenu", "GFX_PlayerVanityMenu", "GFX_PreMatchLobby", "GFX_HudMatchInfo",
    "GFX_Hud", "GFX_RenderToTexture", "GFx_ReplayHud", "GFX_EndGameMenu", "GFX_WinnerMenu", "GFX_PlayerInteractionMenu",
];

/// Longest title accepted, in characters.
pub const MAX_LEN: usize = 40;

/// Where titles are read from: a table, then its text, colour and glow columns.
const SOURCES: [[&str; 4]; 4] = [
    ["PlayerInfo", "XPTitle", "TitleColor", "TitleGlowColor"],
    ["LocalPlayer", "XPTitle", "", ""],
    ["PlayerTitlesPlayerTitles", "Text", "Color", "GlowColor"],
    ["PartyMemberProfile", "TitleText", "TitleColor", "TitleGlowColor"],
];

/// What to show, and in place of which title. Texts come from [`clean`].
pub struct Title {
    pub owned: String,
    pub custom: String,
    pub color: [u8; 3],
}

impl Title {
    /// Text and glow colours, as 0xRRGGBB: the letters are a lighter shade so
    /// they stand out from their glow, like a neon tube.
    fn neon(&self) -> [u32; 2] {
        let hex = |c: [u8; 3]| u32::from_be_bytes([0, c[0], c[1], c[2]]);
        // 0 means "no glow" to the game.
        [hex(self.color.map(|v| v + (255 - v) / 3)), hex(self.color).max(1)]
    }
}

const TAG_ABC: u16 = 82;
const AS3_NAMESPACE: &str = "http://adobe.com/AS3/2006/builtin";

/// Trims and upper-cases a title the way the game shows it.
pub fn clean(text: &str) -> Result<String> {
    let t = text.trim().to_uppercase();
    if t.is_empty() || t.chars().count() > MAX_LEN || t.chars().any(char::is_control) {
        return Err(Error::msg(format!("Un titre fait entre 1 et {MAX_LEN} caractères.")));
    }
    Ok(t)
}

fn bad() -> Error {
    Error::msg("Interface du jeu non reconnue : Wrap doit être mis à jour pour changer les titres.")
}

/// Reads ActionScript bytecode ("ABC") structures.
struct Reader<'a> {
    d: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let b = self.at.checked_add(n).and_then(|end| self.d.get(self.at..end)).ok_or_else(bad)?;
        self.at += n;
        Ok(b)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }
    fn u30(&mut self) -> Result<u32> {
        let mut v = 0u32;
        for k in 0..5 {
            let b = self.u8()?;
            v |= ((b & 0x7f) as u32).wrapping_shl(7 * k);
            if b & 0x80 == 0 {
                break;
            }
        }
        Ok(v)
    }
    fn skip(&mut self, n: u32) -> Result<()> {
        for _ in 0..n {
            self.u30()?;
        }
        Ok(())
    }
    /// Entries of a constant pool (entry 0 is implicit).
    fn pool(&mut self) -> Result<u32> {
        Ok(self.u30()?.saturating_sub(1))
    }
    fn traits(&mut self) -> Result<()> {
        for _ in 0..self.u30()? {
            self.u30()?;
            let kind = self.u8()?;
            self.skip(2)?;
            if matches!(kind & 15, 0 | 6) && self.u30()? != 0 {
                self.u8()?;
            }
            if kind & 0x40 != 0 {
                let n = self.u30()?;
                self.skip(n)?;
            }
        }
        Ok(())
    }
}

fn put_u30(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// A function that only returns one value of a title.
struct Getter {
    source: &'static [&'static str; 4],
    /// 1 text, 2 colour, 3 glow: its place in `source`.
    column: usize,
    /// Where the code names the column.
    named_at: std::ops::Range<usize>,
}

/// Recognizes those functions: a few known instructions, ending with
/// "return getValue(table, row, column)".
fn title_getter(code: &[u8], strings: &[&[u8]]) -> Option<Getter> {
    let mut r = Reader { d: code, at: 0 };
    let (mut pushed, mut named_at, mut last_call_args) = (vec![], 0..0, 0);
    loop {
        match r.u8().ok()? {
            0xd0 | 0xd1 | 0x30 => {}
            0x60 | 0x66 | 0x5d => r.skip(1).ok()?,
            0x24 => {
                r.u8().ok()?;
            }
            0x2c => {
                let at = r.at;
                pushed.push(*strings.get(r.u30().ok()? as usize)?);
                named_at = at..r.at;
            }
            0x4f => r.skip(2).ok()?,
            0x46 => {
                r.u30().ok()?;
                last_call_args = r.u30().ok()?;
            }
            0x48 if r.at == code.len() && last_call_args == 3 => break,
            _ => return None,
        }
    }
    let [table, column] = pushed[..] else { return None };
    let source = SOURCES.iter().find(|s| s[0].as_bytes() == table)?;
    let column = (1..4).find(|&c| source[c].as_bytes() == column)?;
    Some(Getter { source, column, named_at })
}

/// Rewrites one block of bytecode. `None` when it shows no title.
fn retitle_abc(abc: &[u8], title: &Title) -> Result<Option<Vec<u8>>> {
    let mut r = Reader { d: abc, at: 4 };
    let n = r.pool()?;
    r.skip(n)?;
    let uints_at = r.at;
    let uints = r.pool()?;
    let uints_from = r.at;
    r.skip(uints)?;
    let uints_end = r.at;
    let doubles = r.pool()? as usize;
    r.bytes(doubles.checked_mul(8).ok_or_else(bad)?)?;
    let strings_at = r.at;
    let mut strings: Vec<&[u8]> = vec![b""];
    let n = r.pool()?;
    let strings_from = r.at;
    for _ in 0..n {
        let n = r.u30()? as usize;
        strings.push(r.bytes(n)?);
    }
    let strings_end = r.at;
    let mut namespaces = vec![0];
    for _ in 0..r.pool()? {
        r.u8()?;
        namespaces.push(r.u30()?);
    }
    for _ in 0..r.pool()? {
        let n = r.u30()?;
        r.skip(n)?;
    }
    let text = |i: u32| strings.get(i as usize).copied().unwrap_or_default();
    let mut upper = None;
    for i in 1..=r.pool()? {
        match r.u8()? {
            0x07 | 0x0d => {
                let (ns, name) = (r.u30()?, r.u30()?);
                if text(name) == b"toUpperCase" && namespaces.get(ns as usize).is_some_and(|&n| text(n) == AS3_NAMESPACE.as_bytes()) {
                    upper = Some(i);
                }
            }
            0x09 | 0x0e => r.skip(2)?,
            0x0f | 0x10 | 0x1b | 0x1c => r.skip(1)?,
            0x11 | 0x12 => {}
            0x1d => {
                r.skip(1)?;
                let n = r.u30()?;
                r.skip(n)?;
            }
            _ => return Err(bad()),
        }
    }
    for _ in 0..r.u30()? {
        let params = r.u30()?;
        r.skip(params + 2)?;
        let flags = r.u8()?;
        if flags & 0x08 != 0 {
            for _ in 0..r.u30()? {
                r.u30()?;
                r.u8()?;
            }
        }
        if flags & 0x80 != 0 {
            r.skip(params)?;
        }
    }
    for _ in 0..r.u30()? {
        r.u30()?;
        let n = r.u30()?;
        r.skip(n * 2)?;
    }
    let classes = r.u30()?;
    for _ in 0..classes {
        r.skip(2)?;
        if r.u8()? & 0x08 != 0 {
            r.u30()?;
        }
        let n = r.u30()?;
        r.skip(n + 1)?;
        r.traits()?;
    }
    // Class statics, then scripts: an initializer and its traits each.
    for _ in 0..classes {
        r.u30()?;
        r.traits()?;
    }
    for _ in 0..r.u30()? {
        r.u30()?;
        r.traits()?;
    }

    // New constants go at the end of their pools, so the others keep their
    // numbers: `uints + 1` and the next, `count` and the next.
    let count = strings.len() as u32;
    let mut out = abc[..uints_at].to_vec();
    put_u30(&mut out, uints + 3);
    out.extend_from_slice(&abc[uints_from..uints_end]);
    for c in title.neon() {
        put_u30(&mut out, c);
    }
    out.extend_from_slice(&abc[uints_end..strings_at]);
    put_u30(&mut out, count + 2);
    out.extend_from_slice(&abc[strings_from..strings_end]);
    for s in [&title.owned, &title.custom] {
        put_u30(&mut out, s.len() as u32);
        out.extend_from_slice(s.as_bytes());
    }
    let mut copied = strings_end;
    let mut changed = 0;
    for _ in 0..r.u30()? {
        r.skip(2)?;
        let locals_at = r.at;
        let locals = r.u30()?;
        let scopes_at = r.at;
        r.skip(2)?;
        let len_at = r.at;
        let len = r.u30()? as usize;
        let code = r.bytes(len)?;
        let exceptions_at = r.at;
        let exceptions = r.u30()?;
        r.skip(exceptions * 5)?;
        r.traits()?;
        let getter = title_getter(code, &strings).filter(|_| exceptions == 0);
        let Some(getter) = getter else { continue };
        let upper = upper.ok_or_else(bad)?;
        // text = getValue(table, row, text column);
        // if (text && text.toUpperCase() == owned) return ours;
        // return text, or for a colour go on with the original function.
        let get = |out: &mut Vec<u8>, op: u8| {
            out.push(op);
            put_u30(out, locals);
        };
        let mut hit = vec![];
        get(&mut hit, 0x62);
        hit.push(0x46);
        put_u30(&mut hit, upper);
        hit.push(0);
        hit.push(0x2c);
        put_u30(&mut hit, count);
        let mut ret = vec![];
        match getter.column {
            1 => {
                ret.push(0x2c);
                put_u30(&mut ret, count + 1);
            }
            c => {
                ret.push(0x2e);
                put_u30(&mut ret, uints + c as u32 - 1);
            }
        }
        ret.push(0x48);
        let jump = |out: &mut Vec<u8>, op: u8, by: usize| {
            out.push(op);
            out.extend_from_slice(&(by as u32).to_le_bytes()[..3]);
        };
        let text_column = strings.iter().position(|s| *s == getter.source[1].as_bytes()).ok_or_else(bad)?;
        let mut new = code[..getter.named_at.start].to_vec();
        put_u30(&mut new, text_column as u32);
        new.extend_from_slice(&code[getter.named_at.end..code.len() - 1]);
        new.push(0x85); // as a string
        get(&mut new, 0x63);
        get(&mut new, 0x62);
        jump(&mut new, 0x12, hit.len() + 4 + ret.len()); // empty: skip both
        new.extend_from_slice(&hit);
        jump(&mut new, 0x14, ret.len()); // another title: skip the return
        new.extend_from_slice(&ret);
        if getter.column == 1 {
            get(&mut new, 0x62);
            new.push(0x48);
        } else {
            new.extend_from_slice(code.strip_prefix(&[0xd0, 0x30]).ok_or_else(bad)?); // scope already set
        }

        out.extend_from_slice(&abc[copied..locals_at]);
        put_u30(&mut out, locals + 1);
        out.extend_from_slice(&abc[scopes_at..len_at]);
        put_u30(&mut out, new.len() as u32);
        out.extend_from_slice(&new);
        copied = exceptions_at;
        changed += 1;
    }
    if r.at != abc.len() {
        return Err(bad());
    }
    out.extend_from_slice(&abc[copied..]);
    Ok((changed > 0).then_some(out))
}

/// Rewrites a Scaleform movie. `None` when it shows no title.
fn retitle_movie(movie: &[u8], title: &Title) -> Result<Option<Vec<u8>>> {
    let mut r = Reader { d: movie, at: 8 };
    if !movie.starts_with(b"GFX") {
        return Err(bad());
    }
    let bits = (r.u8()? >> 3) as usize; // size of the frame rectangle's fields
    r.at = 8 + (5 + bits * 4).div_ceil(8) + 4;
    let mut out = movie[..r.at].to_vec();
    let mut changed = false;
    while r.at < movie.len() {
        let start = r.at;
        let head = u16::from_le_bytes(r.bytes(2)?.try_into().unwrap());
        let len = match head & 63 {
            63 => u32::from_le_bytes(r.bytes(4)?.try_into().unwrap()) as usize,
            n => n as usize,
        };
        let tag = r.bytes(len)?;
        if head >> 6 == TAG_ABC {
            // Flags and a name come before the bytecode.
            let code = 4 + tag.iter().skip(4).position(|&b| b == 0).ok_or_else(bad)? + 1;
            if let Some(abc) = retitle_abc(&tag[code..], title)? {
                out.extend_from_slice(&(TAG_ABC << 6 | 63).to_le_bytes());
                out.extend_from_slice(&((code + abc.len()) as u32).to_le_bytes());
                out.extend_from_slice(&tag[..code]);
                out.extend_from_slice(&abc);
                changed = true;
                continue;
            }
        }
        out.extend_from_slice(&movie[start..r.at]);
    }
    let size = out.len() as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(changed.then_some(out))
}

/// Makes the movies of a package show `title` wherever they would show the
/// owned one. `None` when the package shows no title.
pub fn retitle_package(file: Vec<u8>, package: &str, keys: &KeyRing, title: &Title) -> Result<Option<Vec<u8>>> {
    let first = keys.for_package(&file_stem(package));
    let mut pkg = first
        .and_then(|k| EditPackage::open(&file, &[k]).ok())
        .map(Ok)
        .unwrap_or_else(|| EditPackage::open(&file, &keys.all))
        .map_err(|e| Error::msg(format!("{package}: {e}")))?;
    drop(file);
    let names = Package { names: pkg.names.iter().map(|n| n.text.clone()).collect(), imports: vec![], exports: vec![] };
    let mut changed = false;
    for i in 0..pkg.exports.len() {
        if pkg.object_name(pkg.exports[i].class) != "SwfMovie" {
            continue;
        }
        let d = &pkg.exports[i].data;
        let Some(p) = props::read(&names, d).unwrap_or_default().into_iter().find(|p| p.path == "RawData") else { continue };
        // An array of bytes: its count, then the movie.
        let Some(movie) = d.get(p.at + 4..p.at + p.size) else { continue };
        let Some(movie) = retitle_movie(movie, title)? else { continue };
        let mut new = d[..p.at - 8].to_vec();
        new.extend_from_slice(&(movie.len() as i32 + 4).to_le_bytes());
        new.extend_from_slice(&d[p.at - 4..p.at]);
        new.extend_from_slice(&(movie.len() as i32).to_le_bytes());
        new.extend_from_slice(&movie);
        new.extend_from_slice(&d[p.at + p.size..]);
        pkg.exports[i].data = new.into();
        changed = true;
    }
    if !changed {
        return Ok(None);
    }
    let out = pkg.write().map_err(|e| Error::msg(e.to_string()))?;
    drop(pkg);
    Package::open(&out, package, keys)?;
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Smallest movie with a text getter, an unrelated one and a glow getter.
    fn movie() -> Vec<u8> {
        let mut abc = vec![16, 0, 46, 0];
        abc.extend([0, 0, 0]); // no numbers
        let strings = ["PlayerInfo", "XPTitle", "Name", "toUpperCase", AS3_NAMESPACE, "getValue", "TitleGlowColor"];
        abc.push(strings.len() as u8 + 1);
        for s in strings {
            abc.push(s.len() as u8);
            abc.extend(s.as_bytes());
        }
        abc.extend([2, 0x08, 5, 0]); // one namespace, no set
        abc.extend([3, 0x07, 1, 4, 0x07, 1, 6]); // toUpperCase, getValue
        abc.push(3);
        abc.extend([0; 12]); // three functions
        abc.extend([0, 0, 0]); // no metadata, class, script
        abc.push(3);
        for (function, column) in [(0, 2), (1, 3), (2, 7)] {
            let code = [0xd0, 0x30, 0x60, 2, 0x2c, 1, 0xd0, 0x2c, column, 0x46, 2, 3, 0x48];
            abc.extend([function, 4, 1, 0, 1, code.len() as u8]);
            abc.extend(code);
            abc.extend([0, 0]);
        }
        let mut m = b"GFX\x0c\0\0\0\0".to_vec();
        m.extend([0, 0, 0, 1, 0]); // empty frame, rate, count
        m.extend((TAG_ABC << 6 | 63).to_le_bytes());
        m.extend((abc.len() as u32 + 5).to_le_bytes());
        m.extend([1, 0, 0, 0, 0]);
        m.extend(abc);
        m.extend([0, 0]); // end tag
        let n = m.len() as u32;
        m[4..8].copy_from_slice(&n.to_le_bytes());
        m
    }

    #[test]
    fn only_the_title_function_changes() {
        let before = movie();
        let title = Title { owned: "ROOKIE".into(), custom: "LE PLUS FORT".into(), color: [255, 0, 0] };
        let after = retitle_movie(&before, &title).unwrap().unwrap();
        assert_eq!(u32::from_le_bytes(after[4..8].try_into().unwrap()) as usize, after.len());
        let has = |m: &[u8], b: &[u8]| m.windows(b.len()).any(|w| w == b);
        // Strings 8 and 9 are the new ones: compare with 8, return 9.
        let compare = [0x85, 0x63, 1, 0x62, 1, 0x12, 14, 0, 0, 0x62, 1, 0x46, 1, 0, 0x2c, 8, 0x14, 3, 0, 0];
        assert!(has(&after, &[&compare[..], &[0x2c, 9, 0x48, 0x62, 1, 0x48]].concat()));
        // The glow reads the text (string 2), returns our second number, or
        // reads its own column (string 7) as before.
        let read = |column| [0x60, 2, 0x2c, 1, 0xd0, 0x2c, column, 0x46, 2, 3];
        assert!(has(&after, &[&read(2)[..], &compare, &[0x2e, 2, 0x48], &read(7), &[0x48]].concat()));
        assert!(has(&after, &[&[13, 0xd0, 0x30][..], &read(3), &[0x48]].concat()), "the other function is untouched");
        assert!(retitle_movie(&after[..after.len() - 9], &title).is_err(), "a cut movie is refused");
    }

    #[test]
    fn neon_always_glows() {
        let neon = |color| Title { owned: String::new(), custom: String::new(), color }.neon();
        assert_eq!(neon([255, 0, 0]), [0xff5555, 0xff0000]);
        assert_eq!(neon([0, 0, 0]), [0x555555, 1], "black still glows");
    }

    #[test]
    fn titles_are_cleaned_and_bounded() {
        assert_eq!(clean("  le plus fort ").unwrap(), "LE PLUS FORT");
        for t in ["", "   ", "a\nb", &"x".repeat(MAX_LEN + 1)] {
            assert!(clean(t).is_err());
        }
    }
}
