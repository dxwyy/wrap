// Item pictures are read from the install, decoded, cached outside the game,
// and the game folder is never written to.

mod common;
use common::*;
use std::fs;
use std::sync::Arc;
use veneer_core::guard::GameDir;
use veneer_core::testkit::fake_texture_package;
use veneer_core::thumbs::{decode, Format, Thumbs};

fn rgba_of_png(png_bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let dec = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    (info.width, info.height, buf[..info.buffer_size()].to_vec())
}

fn thumbs(g: &FakeGame) -> Thumbs {
    Thumbs { game: GameDir::open(&g.cooked).unwrap(), keys: Arc::new(keyring()), cache_dir: g.data.join("thumbs") }
}

#[test]
fn reads_the_item_picture_from_its_thumbnail_package() {
    let g = FakeGame::new();
    fs::write(g.cooked.join("Body_Octane_T_SF.upk"), fake_texture_package("Body_Octane_T", &KEY_FENNEC, 64, 32, 0xF800)).unwrap();
    let before = snapshot(&g.cooked);

    let t = thumbs(&g);
    let png = t.png(&items()[0]).expect("picture");
    let (w, h, px) = rgba_of_png(&png);
    assert_eq!((w, h), (64, 32));
    assert_eq!(&px[..4], &[255, 0, 0, 255], "solid red");

    // Cached outside the game; the game folder is untouched.
    assert!(g.data.join("thumbs/body_octane_t.png").exists());
    assert_eq!(snapshot(&g.cooked), before);
    fs::remove_file(g.cooked.join("Body_Octane_T_SF.upk")).unwrap();
    assert_eq!(t.png(&items()[0]), Some(png), "served from cache");
}

#[test]
fn picks_a_mip_that_fits_the_size_limit() {
    let g = FakeGame::new();
    fs::write(g.cooked.join("Body_Fennec_T_SF.upk"), fake_texture_package("Body_Fennec_T", &KEY_OCTANE, 512, 512, 0x07E0)).unwrap();
    let (w, h, px) = rgba_of_png(&thumbs(&g).png(&items()[1]).unwrap());
    assert_eq!((w, h), (256, 256), "the 512 mip is too big, its 256 mip is used");
    assert_eq!(&px[..4], &[0, 255, 0, 255]);
}

#[test]
fn missing_or_broken_pictures_give_none() {
    let g = FakeGame::new();
    fs::write(g.cooked.join("Body_Dominus_T_SF.upk"), b"not a package").unwrap();
    let t = thumbs(&g);
    assert!(t.png(&items()[0]).is_none(), "no thumbnail package");
    assert!(t.png(&items()[2]).is_none(), "garbage package");
    assert!(t.png(&items()[5]).is_none(), "package name with ..");
}

#[test]
fn decodes_dxt1_dxt5_and_bgra() {
    // DXT1: colour0 = blue, every index 0.
    let img = decode(Format::Dxt1, 4, 4, &[0x1F, 0x00, 0, 0, 0, 0, 0, 0]).unwrap();
    assert_eq!(&img.rgba[..4], &[0, 0, 255, 255]);
    // DXT5: alpha0 = 128 everywhere, colour = white.
    let mut blk = vec![128, 0, 0, 0, 0, 0, 0, 0];
    blk.extend_from_slice(&[0xFF, 0xFF, 0, 0, 0, 0, 0, 0]);
    let img = decode(Format::Dxt5, 4, 4, &blk).unwrap();
    assert_eq!(&img.rgba[..4], &[255, 255, 255, 128]);
    // BGRA in memory → RGBA.
    let img = decode(Format::Bgra8, 1, 1, &[1, 2, 3, 4]).unwrap();
    assert_eq!(img.rgba, vec![3, 2, 1, 4]);
    // Too little data is refused, not read past the end.
    assert!(decode(Format::Dxt1, 8, 8, &[0; 8]).is_none());
}
