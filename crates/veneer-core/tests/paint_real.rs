// Paints a real game package. The file never ships with Veneer: set
// VENEER_SAMPLE_DIR to a folder holding Boost_AlphaReward_SF.upk (for
// example downloaded with your own Epic account) to run this test.

mod common;
use common::snapshot;
use std::fs;
use veneer_core::manager::{Manager, SwapState};
use veneer_core::paint::Paint;
use veneer_core::upk::crypto::KeyRing;
use veneer_core::upk::package::Package;
use veneer_core::upk::props;

const FILE: &str = "Boost_AlphaReward_SF.upk";
const GOLD_RUSH: i64 = 32;

fn sample() -> Option<Vec<u8>> {
    let dir = std::env::var_os("VENEER_SAMPLE_DIR")?;
    fs::read(std::path::Path::new(&dir).join(FILE)).ok()
}

fn core_colour(file: &[u8], keys: &KeyRing) -> [f32; 3] {
    let pkg = Package::open(file, FILE, keys).unwrap();
    let e = pkg.exports.iter().find(|e| pkg.class_of(e) == "DistributionVectorParticleParameter" && props::read(&pkg, &e.data).unwrap().iter().any(|p| p.path == "ParameterName" && pkg.name(i32::from_le_bytes(e.data[p.at..p.at + 4].try_into().unwrap())) == "CoreColor")).unwrap();
    let p = props::read(&pkg, &e.data).unwrap().into_iter().find(|p| p.path == "Constant").unwrap();
    [0, 4, 8].map(|k| f32::from_le_bytes(e.data[p.at + k..p.at + k + 4].try_into().unwrap()))
}

#[test]
fn gold_rush_turns_pink_and_restores() {
    let Some(original) = sample() else {
        eprintln!("VENEER_SAMPLE_DIR not set: skipped");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let cooked = tmp.path().join("rocketleague/TAGame/CookedPCConsole");
    fs::create_dir_all(&cooked).unwrap();
    fs::write(cooked.join("TAGame.upk"), b"x").unwrap();
    fs::write(cooked.join("Engine.upk"), b"x").unwrap();
    fs::write(cooked.join(FILE), &original).unwrap();
    let before = snapshot(&cooked);

    let keys = KeyRing::load(veneer_core::BUNDLED_KEYS, veneer_core::BUNDLED_KEYS_MAP);
    let items = veneer_core::load_items(veneer_core::BUNDLED_ITEMS).unwrap();
    let mut m = Manager::open(tmp.path().join("data"), items, keys.clone()).unwrap();
    m.set_game_path(&cooked).unwrap();

    let pink = Paint { name: "Pink".into(), rgb: [242, 108, 180] };
    let rec = m.apply(GOLD_RUSH, None, Some(pink.clone()), false).unwrap();
    assert_eq!(rec.paint, Some(pink));
    assert_eq!(m.status(false).swaps[0].state, SwapState::Active);

    let painted = fs::read(cooked.join(FILE)).unwrap();
    let c = core_colour(&painted, &keys);
    assert!((c[0] - 2.5).abs() < 1e-3 && c[2] > c[1], "CoreColor should be pink: {c:?}");
    let pkg = Package::open(&painted, FILE, &keys).unwrap();
    assert_eq!(pkg.exports.len(), Package::open(&original, FILE, &keys).unwrap().exports.len());

    m.restore_all(false).unwrap();
    assert_eq!(snapshot(&cooked), before, "byte-for-byte original after restore");
}
