// Paints a real game package. The file never ships with Wrap: set
// WRAP_SAMPLE_DIR to a folder holding Boost_AlphaReward_SF.upk (for
// example downloaded with your own Epic account) to run this test.

mod common;
use common::snapshot;
use std::fs;
use wrap_core::manager::{Manager, SwapState};
use wrap_core::paint::Paint;
use wrap_core::upk::crypto::KeyRing;
use wrap_core::upk::edit::EditPackage;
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
    // The game accepts the file, and finds the item where it looks for it.
    assert!(m.status(false).swaps.iter().all(|s| !s.outdated));
    let (pkg, path) = (EditPackage::open(&out, &keys.all).unwrap(), &m.item(o).unwrap().asset_path);
    assert!((1..=pkg.exports.len() as i32).any(|r| pkg.path(r).eq_ignore_ascii_case(path)), "{path}");
    m.restore_all(false).unwrap();
    assert_eq!(snapshot(&cooked), before);
}

/// Splash is right in its package, Wing Wraith in a folder of its own.
#[test]
fn explosions_kept_at_another_depth_are_found() {
    let files = ["explosion_splash_SF.upk", "Explosion_SplitEnergy_SF.upk"];
    on_real_files(&files, "explosion_splash", Some("Explosion_SplitEnergy"), None, |_, _| {});
    on_real_files(&files, "Explosion_SplitEnergy", Some("explosion_splash"), None, |_, _| {});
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
        assert!(pkg.names.iter().any(|n| n == "IncludePaintIDs"), "the item's accepted paints stay readable");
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

#[test]
fn ball_texture_is_stored_whole_in_the_package() {
    use wrap_core::thumbs::{texture_image, Image};
    let Some(dir) = std::env::var_os("WRAP_SAMPLE_DIR").map(std::path::PathBuf::from) else { return };
    let file = "GameInfo_Soccar_SF.upk";
    let Ok(original) = fs::read(dir.join(file)) else { return };
    let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    // Left half red, right half blue, at a size other than the texture's.
    let (w, h) = (300u32, 200u32);
    let rgba = (0..w * h).flat_map(|i| if i % w < w / 2 { [230, 20, 20, 255] } else { [20, 20, 230, 255] }).collect();
    let img = Image { width: w, height: h, rgba };
    let out = wrap_core::texture::replace_texture(&original, file, "Ball_Default00_D", &img, &keys).unwrap();
    let pkg = Package::open(&out, file, &keys).unwrap();
    let e = pkg.exports.iter().find(|e| pkg.name(e.name) == "Ball_Default00_D").unwrap();
    let full = texture_image(&pkg, e, 4096).unwrap();
    assert_eq!((full.width, full.height), (2048, 2048), "the biggest mip is now in the package");
    let at = |x: u32, y: u32| &full.rgba[((y * 2048 + x) * 4) as usize..][..3];
    assert!(at(100, 1000)[0] > 200 && at(100, 1000)[2] < 60, "{:?}", at(100, 1000));
    assert!(at(1900, 1000)[2] > 200 && at(1900, 1000)[0] < 60, "{:?}", at(1900, 1000));
    let ps = props::read(&pkg, &e.data).unwrap();
    let cache = ps.iter().find(|p| p.path == "TextureFileCacheName").unwrap();
    assert_eq!(pkg.name(i32::from_le_bytes(e.data[cache.at..cache.at + 4].try_into().unwrap())), "None");
    // Everything else in the package is untouched.
    let before = Package::open(&original, file, &keys).unwrap();
    assert_eq!(before.exports.len(), pkg.exports.len());
    for (a, b) in before.exports.iter().zip(&pkg.exports) {
        if before.name(a.name) != "Ball_Default00_D" {
            assert_eq!(a.data, b.data, "{}", before.name(a.name));
        }
    }
}

#[test]
fn ball_skin_applies_and_restores() {
    use wrap_core::thumbs::{encode_png, Image};
    let Some(dir) = std::env::var_os("WRAP_SAMPLE_DIR").map(std::path::PathBuf::from) else { return };
    let file = "GameInfo_Soccar_SF.upk";
    if !dir.join(file).is_file() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let cooked = tmp.path().join("rocketleague/TAGame/CookedPCConsole");
    fs::create_dir_all(&cooked).unwrap();
    for f in ["TAGame.upk", "Engine.upk"] {
        fs::write(cooked.join(f), b"x").unwrap();
    }
    fs::copy(dir.join(file), cooked.join(file)).unwrap();
    let before = snapshot(&cooked);
    let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    let items = wrap_core::load_items(wrap_core::BUNDLED_ITEMS).unwrap();
    let mut m = Manager::open(tmp.path().join("data"), items, keys).unwrap();
    m.set_game_path(&cooked).unwrap();
    let png = encode_png(&Image { width: 64, height: 64, rgba: [250, 120, 200, 255].repeat(64 * 64) }).unwrap();

    assert!(m.apply_ball_skin(&png, "Rose", true).is_err(), "nothing written while the game runs");
    assert_eq!(snapshot(&cooked), before);
    let rec = m.apply_ball_skin(&png, "Rose", false).unwrap();
    assert_eq!(rec.file, file);
    let st = m.status(false);
    assert_eq!((st.swaps[0].skin.as_deref(), st.swaps[0].state), (Some("Rose"), SwapState::Active));
    assert!(m.apply_ball_skin(b"not a png", "x", false).is_err());
    // Applying another skin replaces the first, built from the original.
    m.apply_ball_skin(&png, "Rose 2", false).unwrap();
    assert_eq!(m.status(false).swaps.len(), 1);
    m.save_preset("p").unwrap();
    m.restore_all(false).unwrap();
    assert_eq!(snapshot(&cooked), before, "byte-for-byte original after restore");
}

/// A custom title over every interface package: one swap, undone as one.
#[test]
fn custom_title_applies_and_restores() {
    let Some(dir) = std::env::var_os("WRAP_SAMPLE_DIR").map(std::path::PathBuf::from) else { return };
    let tmp = tempfile::tempdir().unwrap();
    let cooked = tmp.path().join("rocketleague/TAGame/CookedPCConsole");
    fs::create_dir_all(&cooked).unwrap();
    for f in ["TAGame.upk", "Engine.upk"] {
        fs::write(cooked.join(f), b"x").unwrap();
    }
    for p in wrap_core::title::PACKAGES {
        let f = if p == "Startup" { "Startup.upk".to_string() } else { format!("{p}_SF.upk") };
        if !dir.join(&f).is_file() {
            eprintln!("{f} not in WRAP_SAMPLE_DIR: skipped");
            return;
        }
        fs::copy(dir.join(&f), cooked.join(&f)).unwrap();
    }
    let before = snapshot(&cooked);
    let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    let items = wrap_core::load_items(wrap_core::BUNDLED_ITEMS).unwrap();
    let mut m = Manager::open(tmp.path().join("data"), items, keys).unwrap();
    m.set_game_path(&cooked).unwrap();

    assert!(m.apply_title("Rookie", "Le plus fort", [255, 0, 0], true).is_err(), "refused while the game runs");
    assert!(m.apply_title("Rookie", " ", [255, 0, 0], false).is_err(), "no text");
    assert_eq!(snapshot(&cooked), before, "a refusal writes nothing");

    m.apply_title("Rookie", "Le plus fort", [255, 0, 0], false).unwrap();
    m.apply_title("Rookie", "Le meilleur", [0, 200, 255], false).unwrap(); // over the first one
    let s = m.status(false);
    assert_eq!((s.swaps.len(), s.swaps[0].state, s.changed_files.len()), (1, SwapState::Active, 0));
    assert_eq!(s.swaps[0].skin.as_deref(), Some("ROOKIE → LE MEILLEUR"));
    let after = snapshot(&cooked);
    assert_eq!(before.iter().zip(&after).filter(|(a, b)| a != b).count(), wrap_core::title::PACKAGES.len());

    // A game update replaces one file: the title shows as changed, and undoing
    // it leaves that file alone.
    fs::write(cooked.join("GFX_Hud_SF.upk"), b"new version").unwrap();
    assert_eq!(m.status(false).swaps[0].state, SwapState::Overwritten);
    assert_eq!(m.restore_all(false).unwrap(), 1);
    assert_eq!(fs::read(cooked.join("GFX_Hud_SF.upk")).unwrap(), b"new version");
    fs::copy(dir.join("GFX_Hud_SF.upk"), cooked.join("GFX_Hud_SF.upk")).unwrap();
    assert_eq!(snapshot(&cooked), before, "byte-for-byte original after restore");
    assert!(m.status(false).swaps.is_empty());
}

/// The boost gauge's logo and the title share the HUD's file: each can be
/// changed and undone without touching the other.
#[test]
fn gauge_logo_and_title_live_together() {
    let Some(dir) = std::env::var_os("WRAP_SAMPLE_DIR").map(std::path::PathBuf::from) else { return };
    let name = |p: &str| if p == "Startup" { "Startup.upk".to_string() } else { format!("{p}_SF.upk") };
    if wrap_core::title::PACKAGES.iter().any(|p| !dir.join(name(p)).is_file()) {
        eprintln!("interface packages not all in WRAP_SAMPLE_DIR: skipped");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let cooked = tmp.path().join("rocketleague/TAGame/CookedPCConsole");
    fs::create_dir_all(&cooked).unwrap();
    for f in ["TAGame.upk", "Engine.upk"] {
        fs::write(cooked.join(f), b"x").unwrap();
    }
    for p in wrap_core::title::PACKAGES {
        fs::copy(dir.join(name(p)), cooked.join(name(p))).unwrap();
    }
    let before = snapshot(&cooked);
    let hud = cooked.join("GFX_Hud_SF.upk");
    let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    let items = wrap_core::load_items(wrap_core::BUNDLED_ITEMS).unwrap();
    let mut m = Manager::open(tmp.path().join("data"), items, keys.clone()).unwrap();
    m.set_game_path(&cooked).unwrap();
    // (movie, gauge background) in the HUD's file.
    let parts = || {
        let pkg = Package::open(&fs::read(&hud).unwrap(), "GFX_Hud_SF.upk", &keys).unwrap();
        let get = |class: &str, name: &str| pkg.exports.iter().find(|e| pkg.class_of(e) == class && pkg.name(e.name) == name).unwrap().data.clone();
        (get("SwfMovie", "HUD"), get("Texture2D", "BoostMeter_Background"))
    };
    let own = parts();
    let logo = wrap_core::thumbs::encode_png(&wrap_core::thumbs::Image { width: 300, height: 300, rgba: [0, 120, 255, 255].repeat(300 * 300) }).unwrap();

    m.apply_gauge(Some(&logo), "logo", None, false).unwrap();
    let gauge = parts();
    assert!(gauge.0 == own.0 && gauge.1 != own.1);
    assert_eq!(gauge.1.len(), own.1.len());
    let shown = wrap_core::texture::read_png(&m.gauge_picture().unwrap()).unwrap();
    assert!(shown.rgba[(128 * 256 + 128) * 4 + 2] > 200, "the logo is in the middle");

    m.apply_title("Rookie", "Le plus fort", [255, 0, 0], false).unwrap();
    let both = parts();
    assert!(both.0 != own.0 && both.1 == gauge.1);
    let s = m.status(false);
    assert_eq!((s.swaps.len(), s.changed_files.len()), (2, 0));

    // Change the title again, then undo the gauge first.
    let size = fs::metadata(&hud).unwrap().len();
    m.apply_title("Rookie", "Le meilleur", [0, 255, 0], false).unwrap();
    assert!(parts().1 == gauge.1);
    assert!(fs::metadata(&hud).unwrap().len().abs_diff(size) < 10_000, "the file does not grow with each title");
    let id = |m: &Manager, item: i64| m.status(false).swaps.iter().find(|s| s.owned.id == item).unwrap().id.clone();
    let gauge_id = id(&m, wrap_core::manager::GAUGE_ID);
    m.revert_swap(&gauge_id, false).unwrap();
    let title = parts();
    assert!(title.0 != own.0 && title.1 == own.1);
    assert_eq!((m.status(false).swaps.len(), m.status(false).changed_files.len()), (1, 0));

    // The other way round: gauge over a title, undo the title first.
    m.apply_gauge(Some(&logo), "logo", None, false).unwrap();
    assert!(parts() == (title.0, gauge.1.clone()));
    m.revert_swap("title", false).unwrap();
    assert!(parts() == gauge);
    m.restore_all(false).unwrap();
    assert_eq!(snapshot(&cooked), before, "byte-for-byte original after restore");
}

/// After a game update every swap is made again from the new files; swaps
/// written by an older Wrap are renewed the same way.
#[test]
fn swaps_are_made_again_after_a_game_update() {
    let Some(dir) = std::env::var_os("WRAP_SAMPLE_DIR").map(std::path::PathBuf::from) else { return };
    let files = ["Skin_Galacticgate_SF.upk", "Skin_bartees_SF.upk", "GameInfo_Soccar_SF.upk", "GFX_Hud_SF.upk"];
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
    let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    let items = wrap_core::load_items(wrap_core::BUNDLED_ITEMS).unwrap();
    let id = |p: &str| items.iter().find(|i| i.asset_package == p).unwrap().id;
    let (neural, affluenter) = (id("Skin_Galacticgate"), id("Skin_bartees"));
    let data = tmp.path().join("data");
    let open = || {
        let mut m = Manager::open(&data, items.clone(), keys.clone()).unwrap();
        m.set_game_path(&cooked).unwrap();
        m
    };
    let mut m = open();
    let png = |rgb: [u8; 3]| wrap_core::thumbs::encode_png(&wrap_core::thumbs::Image { width: 64, height: 64, rgba: [rgb[0], rgb[1], rgb[2], 255].repeat(64 * 64) }).unwrap();

    // The ball's shape comes with its picture.
    let (mesh, _) = m.ball().unwrap();
    assert_eq!((mesh.positions.len(), mesh.normals.len(), mesh.uvs.len()), (2522 * 3, 2522 * 3, 2522 * 2));
    assert_eq!(mesh.indices.len(), 13248);
    assert!(mesh.uvs.iter().all(|v| (-0.01..=1.01).contains(v)), "texture positions in range");

    m.apply_swap(neural, affluenter, false).unwrap();
    m.apply_ball_skin(&png([255, 0, 0]), "rouge", false).unwrap();
    m.apply_gauge(None, "", Some([0, 120, 255]), false).unwrap(); // the bar alone
    m.apply_gauge(Some(&png([0, 255, 0])), "vert", Some([0, 120, 255]), false).unwrap();
    m.apply_gauge(None, "", Some([255, 0, 200]), false).unwrap(); // new colour, same logo
    let gauge = m.status(false).swaps.into_iter().find(|s| s.owned.id == wrap_core::manager::GAUGE_ID).unwrap();
    assert_eq!((gauge.skin.as_deref(), gauge.paint.unwrap().rgb), (Some("vert"), [255, 0, 200]));
    let applied = snapshot(&cooked);

    // An older record: same file, no mark that the item is in place.
    drop(m);
    let state = fs::read_to_string(data.join("state.json")).unwrap();
    fs::write(data.join("state.json"), state.replace("\"placed\": true", "\"placed\": false")).unwrap();
    let mut m = open();
    assert_eq!(m.status(false).swaps.iter().filter(|s| s.outdated).count(), 1, "only the item swap");

    // The update puts every file back, one of them changed.
    for f in files {
        fs::copy(dir.join(f), cooked.join(f)).unwrap();
    }
    let mut newer = fs::read(dir.join(files[0])).unwrap();
    newer.push(0);
    fs::write(cooked.join(files[0]), &newer).unwrap();
    assert_eq!(m.status(false).changed_files.len(), 3);

    let (ok, errors) = m.redo_swaps(false).unwrap();
    assert_eq!((ok, errors), (3, vec![]));
    let s = m.status(false);
    assert!(s.changed_files.is_empty() && s.swaps.iter().all(|s| !s.outdated));
    assert_eq!(snapshot(&cooked), applied, "the same swaps as before the update");
    m.restore_all(false).unwrap();
    assert_eq!(fs::read(cooked.join(files[0])).unwrap(), newer, "back to the updated file, not the old one");
}

/// A custom decal over a decal of the same car: shown under its name, undone,
/// made again after an update. Needs an Octane decal and the one it replaces.
#[test]
fn custom_decal_applies_and_restores() {
    let Some(dir) = std::env::var_os("WRAP_SAMPLE_DIR").map(std::path::PathBuf::from) else { return };
    let files = ["skin_octane_badbeats_SF.upk", "skin_octane_cheesy_SF.upk", "Body_Octane_SF.upk"];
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
    let png = |rgb: [u8; 3]| wrap_core::thumbs::encode_png(&wrap_core::thumbs::Image { width: 256, height: 256, rgba: [rgb[0], rgb[1], rgb[2], 255].repeat(256 * 256) }).unwrap();
    let folder = tmp.path().join("decal");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("d.png"), png([255, 90, 150])).unwrap();
    fs::write(folder.join("m.png"), png([0, 255, 0])).unwrap();
    fs::write(folder.join("x.json"), r#"{"Test": {"BodyID": 23, "SkinID": 8945, "Body": {"Diffuse": "d.png", "1_Diffuse_Skin": "d.png", "2_Diffuse_Skin_Mask": "m.png"}}}"#).unwrap();
    let (decal, _) = wrap_core::decal::CustomDecal::load(&folder.join("x.json"), 0).unwrap();

    let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    let items = wrap_core::load_items(wrap_core::BUNDLED_ITEMS).unwrap();
    let cheesy = items.iter().find(|i| i.asset_package == "skin_octane_cheesy").unwrap().id;
    let affluenter = items.iter().find(|i| i.asset_package == "Skin_bartees").unwrap().id;
    let mut m = Manager::open(tmp.path().join("data"), items, keys.clone()).unwrap();
    m.set_game_path(&cooked).unwrap();
    let car = m.car(23).unwrap();
    assert!(car.shown.iter().map(|s| s[1]).sum::<u32>() < car.indices.len() as u32, "the chassis is not covered");

    assert!(m.apply_decal(affluenter, &decal, false).is_err(), "not a decal of this car");
    let check = |file: &str, object: &str| {
        let pkg = Package::open(&fs::read(cooked.join(file)).unwrap(), file, &keys).unwrap();
        let asset = pkg.exports.iter().find(|e| pkg.class_of(e) == "ProductAsset_Skin_TA" && pkg.name(e.name).eq_ignore_ascii_case(object)).expect("answers to the owned name");
        let int = |d: &[u8], at: usize| i32::from_le_bytes(d[at..at + 4].try_into().unwrap());
        let skin = props::read(&pkg, &asset.data).unwrap().into_iter().find(|p| p.path == "Skin").unwrap();
        let mic = &pkg.exports[int(&asset.data, skin.at) as usize - 1];
        let all = props::read(&pkg, &mic.data).unwrap();
        for (param, rgb) in [("Diffuse", [255u8, 90, 150]), ("1_Diffuse_Skin", [255, 90, 150]), ("2_Diffuse_Skin_Mask", [0, 255, 0])] {
            let name = all.iter().find(|p| p.path.starts_with("TextureParameterValues") && p.name == "ParameterName" && pkg.name(int(&mic.data, p.at)) == param).unwrap();
            let value = all.iter().find(|p| p.path == name.path.replace("ParameterName", "ParameterValue")).unwrap();
            let img = wrap_core::thumbs::texture_image(&pkg, &pkg.exports[int(&mic.data, value.at) as usize - 1], 4096).unwrap();
            assert_eq!((img.width, img.height), (256, 256));
            assert!((0..3).all(|c| img.rgba[c].abs_diff(rgb[c]) < 9), "{param}: {:?}", &img.rgba[..4]);
        }
    };
    m.apply_decal(cheesy, &decal, false).unwrap();
    check("skin_octane_cheesy_SF.upk", "skin_octane_cheesy");
    let s = &m.status(false).swaps[0];
    assert_eq!((s.skin.as_deref(), s.outdated), (Some("Test"), false));
    let applied = snapshot(&cooked);

    let mut newer = fs::read(dir.join(files[1])).unwrap();
    newer.push(0);
    fs::write(cooked.join(files[1]), &newer).unwrap();
    assert_eq!(m.redo_swaps(false).unwrap(), (1, vec![]));
    assert_eq!(snapshot(&cooked), applied);
    m.restore_all(false).unwrap();
    fs::copy(dir.join(files[1]), cooked.join(files[1])).unwrap();
    assert_eq!(snapshot(&cooked), before);

    // On the very decal it is built on.
    m.apply_decal(8945, &decal, false).unwrap();
    check("skin_octane_badbeats_SF.upk", "skin_octane_badbeats");
    m.restore_all(false).unwrap();
    assert_eq!(snapshot(&cooked), before, "byte-for-byte original after restore");
}
