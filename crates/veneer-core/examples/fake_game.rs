// Veneer — GPL-3.0-only.
//! Creates a fake game folder to try Veneer without the game:
//!     cargo run -p veneer-core --example fake_game -- /tmp/fake-rl
//! Packages hold no game content: only a name table encrypted with the
//! bundled keys, so real swaps can run on them.

use std::fs;
use std::path::PathBuf;
use veneer_core::testkit::{fake_package, fake_texture_package};
use veneer_core::upk::crypto::KeyRing;

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("usage: fake_game <folder>"));
    let cooked = root.join("TAGame").join("CookedPCConsole");
    fs::create_dir_all(&cooked).unwrap();
    fs::write(cooked.join("TAGame.upk"), b"fake").unwrap();
    fs::write(cooked.join("Engine.upk"), b"fake").unwrap();
    let ring = KeyRing::load(veneer_core::BUNDLED_KEYS, veneer_core::BUNDLED_KEYS_MAP);
    for (i, obj) in ["WHEEL_Star", "wheel_dragon", "Wheel_SoccerBall", "Boost_Standard", "Boost_Sparkles", "Antenna_8Ball"].iter().enumerate() {
        let key = ring.for_package(obj).unwrap_or(ring.all[i]);
        let sf = format!("{obj}_SF");
        let file = format!("{sf}.upk");
        fs::write(cooked.join(&file), fake_package(&["None", obj, &sf, "Core", "SomeProperty"], &key, file.as_bytes())).unwrap();
        // A flat-colour picture, read back through the real extractor.
        let colours = [0xF81F_u16, 0x07FF, 0xFD20, 0x841F, 0xFFE0, 0x07E0];
        fs::write(cooked.join(format!("{obj}_T_SF.upk")), fake_texture_package(&format!("{obj}_T"), &key, 128, 128, colours[i])).unwrap();
    }
    println!("{}", cooked.display());
}
