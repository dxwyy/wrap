// Paints a real game package. The file never ships with Wrap: set
// WRAP_SAMPLE_DIR to a folder holding Boost_AlphaReward_SF.upk (for
// example downloaded with your own Epic account) to run this test.

mod common;
use common::snapshot;
use std::fs;
use wrap_core::manager::{Manager, SwapState};
use wrap_core::paint::Paint;
use wrap_core::upk::crypto::KeyRing;
use wrap_core::upk::package::Package;
use wrap_core::upk::props;

const FILE: &str = "Boost_AlphaReward_SF.upk";
const GOLD_RUSH: i64 = 32;

fn sample() -> Option<Vec<u8>> {
    let dir = std::env::var_os("WRAP_SAMPLE_DIR")?;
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
        eprintln!("WRAP_SAMPLE_DIR not set: skipped");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let cooked = tmp.path().join("rocketleague/TAGame/CookedPCConsole");
    fs::create_dir_all(&cooked).unwrap();
    fs::write(cooked.join("TAGame.upk"), b"x").unwrap();
    fs::write(cooked.join("Engine.upk"), b"x").unwrap();
    fs::write(cooked.join(FILE), &original).unwrap();
    let before = snapshot(&cooked);

    let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    let items = wrap_core::load_items(wrap_core::BUNDLED_ITEMS).unwrap();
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
        eprintln!("WRAP_SAMPLE_DIR not set: skipped");
        return;
    };
    let dir = std::path::PathBuf::from(std::env::var_os("WRAP_SAMPLE_DIR").unwrap());
    let Ok(standard) = fs::read(dir.join("Boost_Standard_SF.upk")) else {
        eprintln!("Boost_Standard_SF.upk not in WRAP_SAMPLE_DIR: skipped");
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

    let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    let items = wrap_core::load_items(wrap_core::BUNDLED_ITEMS).unwrap();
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

/// Runs one change on a fake game folder made of real packages.
fn on_real_files(files: &[&str], owned: &str, target: Option<&str>, paint: Option<(&str, [u8; 3])>, check: impl Fn(&Package, &KeyRing)) {
    let Some(dir) = std::env::var_os("WRAP_SAMPLE_DIR").map(std::path::PathBuf::from) else { return };
    if files.iter().any(|f| !dir.join(f).is_file()) {
        eprintln!("{files:?} not all in WRAP_SAMPLE_DIR: skipped");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let cooked = tmp.path().join("rocketleague/TAGame/CookedPCConsole");
    fs::create_dir_all(&cooked).unwrap();
    for f in ["TAGame.upk", "Engine.upk"] {
        fs::write(cooked.join(f), b"x").unwrap();
    }
    for f in files {
        fs::copy(dir.join(f), cooked.join(f)).unwrap();
    }
    let before = snapshot(&cooked);
    let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    let items = wrap_core::load_items(wrap_core::BUNDLED_ITEMS).unwrap();
    let id = |pkg: &str| items.iter().find(|i| i.asset_package.eq_ignore_ascii_case(pkg)).unwrap().id;
    let (o, t) = (id(owned), target.map(id));
    let mut m = Manager::open(tmp.path().join("data"), items.clone(), keys.clone()).unwrap();
    m.set_game_path(&cooked).unwrap();
    let rec = m.apply(o, t, paint.map(|(n, rgb)| Paint { name: n.into(), rgb }), false).unwrap();
    let out = fs::read(cooked.join(&rec.file)).unwrap();
    check(&Package::open(&out, &rec.file, &keys).unwrap(), &keys);
    m.restore_all(false).unwrap();
    assert_eq!(snapshot(&cooked), before);
}

#[test]
fn default_trail_in_black_uses_the_games_painted_trail() {
    on_real_files(&["ss_default_SF.upk"], "ss_default", None, Some(("Black", [26, 26, 26])), |pkg, _| {
        let actor = pkg.exports.iter().find(|e| pkg.class_of(e) == "FXActor_TA").unwrap();
        let ps = props::read(pkg, &actor.data).unwrap();
        let component = |k: usize| {
            let p = ps.iter().find(|p| p.path == format!("Attachments[{k}].Component")).unwrap();
            i32::from_le_bytes(actor.data[p.at..p.at + 4].try_into().unwrap())
        };
        assert_eq!(component(0), component(1), "the default trail shows the painted one");
        let d = pkg.exports.iter().find(|e| pkg.class_of(e) == "DistributionVectorParticleParameter").unwrap();
        let p = props::read(pkg, &d.data).unwrap().into_iter().find(|p| p.path == "Constant").unwrap();
        assert_eq!(&d.data[p.at..p.at + 12], &[0u8; 12], "the game's black for this trail");
    });
}

#[test]
fn neural_network_shown_as_cobalt_affluenter() {
    on_real_files(&["Skin_Galacticgate_SF.upk", "Skin_bartees_SF.upk"], "Skin_Galacticgate", Some("Skin_bartees"), Some(("Cobalt", [47, 86, 224])), |pkg, _| {
        let asset = pkg.exports.iter().find(|e| pkg.class_of(e) == "ProductAsset_Skin_TA").unwrap();
        assert!(pkg.name(asset.name).eq_ignore_ascii_case("Skin_Galacticgate"), "answers to the owned name");
        let p = props::read(pkg, &asset.data).unwrap().into_iter().find(|p| p.path == "Skin").unwrap();
        let skin = i32::from_le_bytes(asset.data[p.at..p.at + 4].try_into().unwrap());
        let mic = &pkg.exports[skin as usize - 1];
        let v = props::read(pkg, &mic.data).unwrap().into_iter().find(|p| p.path == "VectorParameterValues[0].ParameterValue").unwrap();
        let c = [0, 4, 8].map(|k| f32::from_le_bytes(mic.data[v.at + k..v.at + k + 4].try_into().unwrap()));
        assert_eq!(c, [0.08, 0.2, 1.0], "official Cobalt on the painted material");
        assert!(!has_paint_settings(pkg), "inventory paint no longer applies");
    });
}

/// Whether a product asset still points to paint settings the game would
/// follow with the owned item's inventory paint.
fn has_paint_settings(pkg: &Package) -> bool {
    pkg.exports.iter().filter(|e| pkg.class_of(e).starts_with("ProductAsset_")).any(|asset| {
        props::read(pkg, &asset.data).unwrap().into_iter().filter(|p| p.path == "Attributes").any(|p| {
            let n = i32::from_le_bytes(asset.data[p.at..p.at + 4].try_into().unwrap()) as usize;
            (0..n).any(|k| {
                let r = i32::from_le_bytes(asset.data[p.at + 4 + 4 * k..p.at + 8 + 4 * k].try_into().unwrap());
                r > 0 && pkg.class_of(&pkg.exports[r as usize - 1]) == "ProductAttribute_PaintSettings_TA"
            })
        })
    })
}

#[test]
fn orange_lunation_style_swap_keeps_the_donors_own_colour() {
    // Swap with no paint: an inventory paint on the owned decal must not
    // carry over to the decal shown in its place.
    on_real_files(&["Skin_Galacticgate_SF.upk", "Skin_bartees_SF.upk"], "Skin_Galacticgate", Some("Skin_bartees"), None, |pkg, _| {
        assert!(!has_paint_settings(pkg));
    });
}

#[test]
fn octane_in_titanium_white() {
    on_real_files(&["Body_Octane_SF.upk"], "Body_Octane", None, Some(("Titanium White", [244, 244, 244])), |pkg, _| {
        let asset = pkg.exports.iter().find(|e| pkg.class_of(e) == "ProductAsset_Body_TA" && pkg.name(e.name) == "Body_Octane").unwrap();
        let ps = props::read(pkg, &asset.data).unwrap();
        let name = ps.iter().find(|p| p.path == "SkinParameters.VectorParameters[2].Name").expect("paint added for decals");
        assert_eq!(pkg.name(i32::from_le_bytes(asset.data[name.at..name.at + 4].try_into().unwrap())), "TrimColor");
        assert_eq!(pkg.exports.iter().filter(|e| pkg.name(e.name).ends_with("_Wrap")).count(), 2, "body and chassis materials");
    });
}

#[test]
fn banner_and_avatar_border_swap() {
    for (owned, target, class) in [
        ("PlayerBanner_Avocado", "PlayerBanner_BobsRamen", "ProductAsset_PlayerBanner_TA"),
        ("avatarborder_braidedrope", "avatarborder_CherryBlossomTree", "ProductAsset_PlayerAvatarBorder_TA"),
    ] {
        let files = [format!("{owned}_SF.upk"), format!("{target}_SF.upk")];
        let files: Vec<&str> = files.iter().map(|s| s.as_str()).collect();
        on_real_files(&files, owned, Some(target), None, |pkg, _| {
            let assets: Vec<_> = pkg.exports.iter().filter(|e| pkg.class_of(e).starts_with("ProductAsset_")).map(|e| (pkg.class_of(e).to_string(), pkg.name(e.name).to_string())).collect();
            assert!(assets.iter().any(|(c, n)| c == class && n.eq_ignore_ascii_case(owned)), "{assets:?}");
            assert!(pkg.exports.len() > 5);
        });
    }
}
