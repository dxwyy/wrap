// Test helpers: a fake game folder and tiny encrypted packages that follow
// the real header layout closely enough for the swap code to run end to end.
#![allow(dead_code)]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use veneer_core::upk::crypto::{Key, KeyRing};
pub use veneer_core::testkit::fake_package;
use veneer_core::Item;

pub const KEY_OCTANE: Key = [0x11; 32];
pub const KEY_FENNEC: Key = [0x22; 32];
pub const KEY_DOMINUS: Key = [0x33; 32];

pub fn keyring() -> KeyRing {
    KeyRing { all: vec![KEY_OCTANE, KEY_FENNEC, KEY_DOMINUS], by_package: HashMap::new() }
}

pub fn item(id: i64, product: &str, category: &str, pkg: &str) -> Item {
    Item {
        id,
        product: product.into(),
        slot: "Body".into(),
        category: category.into(),
        quality: Some("Common".into()),
        paintable: Some(false),
        asset_package: pkg.into(),
        asset_path: format!("{pkg}.{pkg}"),
        object_name: Some(pkg.into()),
        object_class: None,
        is_multi_asset_package: Some(false),
        compatible_body_id: None,
        compatible_body_name: None,
    }
}

pub fn items() -> Vec<Item> {
    vec![
        // Fake packages keep body-like names; what matters is the category.
        item(1, "Octane", "wheels", "Body_Octane"),
        item(2, "Fennec", "wheels", "Body_Fennec"),
        item(3, "Dominus", "wheels", "Body_Dominus"),
        item(4, "Breakout", "wheels", "Body_Breakout"), // no file in the game
        item(5, "OEM", "boost", "Wheel_OEM"),
        item(6, "Evil", "wheels", "../../outside"),
        item(7, "Real Octane", "body", "Body_Octane"),
    ]
}

pub struct FakeGame {
    pub tmp: tempfile::TempDir,
    pub cooked: PathBuf,
    pub data: PathBuf,
}

impl FakeGame {
    pub fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let cooked = tmp.path().join("rocketleague/TAGame/CookedPCConsole");
        fs::create_dir_all(&cooked).unwrap();
        fs::write(cooked.join("TAGame.upk"), b"tagame").unwrap();
        fs::write(cooked.join("Engine.upk"), b"engine").unwrap();
        let w = |name: &str, names: &[&str], key: &Key| fs::write(cooked.join(name), fake_package(names, key, name.as_bytes())).unwrap();
        w("Body_Octane_SF.upk", &["None", "Body_Octane", "Body_Octane_SF", "Core", "SomeProperty"], &KEY_OCTANE);
        w("Body_Fennec_SF.upk", &["None", "Body_Fennec", "Body_Fennec_SF", "Core", "SomeProperty"], &KEY_FENNEC);
        w("Body_Dominus_SF.upk", &["None", "Body_Dominus", "Body_Dominus_SF", "Core", "SomeProperty"], &KEY_DOMINUS);
        w("Wheel_OEM_SF.upk", &["None", "Wheel_OEM", "Core"], &KEY_OCTANE);
        let data = tmp.path().join("appdata");
        Self { tmp, cooked, data }
    }

    pub fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.cooked.join(name)).unwrap()
    }

    pub fn root(&self) -> &Path {
        self.tmp.path()
    }
}

/// Every file under `dir` with its content, to prove nothing else changed.
pub fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((p.clone(), fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}
