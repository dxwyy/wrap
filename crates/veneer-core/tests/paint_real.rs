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

/// Standard boost shown as a Gold Rush, and that Gold Rush painted pink.
#[test]
fn standard_becomes_a_pink_gold_rush_and_restores() {
    let Some(alpha) = sample() else {
        eprintln!("VENEER_SAMPLE_DIR not set: skipped");
        return;
    };
    let dir = std::path::PathBuf::from(std::env::var_os("VENEER_SAMPLE_DIR").unwrap());
    let Ok(standard) = fs::read(dir.join("Boost_Standard_SF.upk")) else {
        eprintln!("Boost_Standard_SF.upk not in VENEER_SAMPLE_DIR: skipped");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let cooked = tmp.path().join("rocketleague/TAGame/CookedPCConsole");
    fs::create_dir_all(&cooked).unwrap();
    fs::write(cooked.join("TAGame.upk"), b"x").unwrap();
    fs::write(cooked.join("Engine.upk"), b"x").unwrap();
    fs::write(cooked.join(FILE), &alpha).unwrap();
    fs::write(cooked.join("Boost_Standard_SF.upk"), &standard).unwrap();
    let before = snapshot(&cooked);

    let keys = KeyRing::load(veneer_core::BUNDLED_KEYS, veneer_core::BUNDLED_KEYS_MAP);
    let items = veneer_core::load_items(veneer_core::BUNDLED_ITEMS).unwrap();
    let standard_id = items.iter().find(|i| i.asset_package == "Boost_Standard" && i.category == "boost").unwrap().id;
    let mut m = Manager::open(tmp.path().join("data"), items, keys.clone()).unwrap();
    m.set_game_path(&cooked).unwrap();

    let pink = Paint { name: "Pink".into(), rgb: [242, 108, 180] };
    let rec = m.apply(standard_id, Some(GOLD_RUSH), Some(pink), false).unwrap();
    assert_eq!(rec.file, "Boost_Standard_SF.upk");
    assert_eq!(rec.target_id, GOLD_RUSH);

    // The Standard file now holds Gold Rush content under Standard's names,
    // encrypted with Standard's key, with pink colours.
    let out = fs::read(cooked.join("Boost_Standard_SF.upk")).unwrap();
    let pkg = Package::open(&out, "Boost_Standard_SF.upk", &keys).unwrap();
    assert!(pkg.names.iter().any(|n| n.eq_ignore_ascii_case("Boost_Standard")), "owned names present");
    assert!(pkg.names.iter().any(|n| n == "AlphaReward_MIC"), "Gold Rush content present");
    let mic = pkg.exports.iter().find(|e| pkg.name(e.name) == "AlphaReward_MIC").unwrap();
    let inner = props::read(&pkg, &mic.data).unwrap().into_iter().find(|p| p.path == "VectorParameterValues[0].ParameterValue").unwrap();
    let c = [0, 4, 8].map(|k| f32::from_le_bytes(mic.data[inner.at + k..inner.at + k + 4].try_into().unwrap()));
    assert!(c[2] > c[1] && (c[0] - 1.5).abs() < 1e-3, "Inner_Color should be pink: {c:?}");
    assert_eq!(fs::read(cooked.join(FILE)).unwrap(), alpha, "the real Gold Rush file is untouched");

    m.restore_all(false).unwrap();
    assert_eq!(snapshot(&cooked), before, "byte-for-byte original after restore");
}
