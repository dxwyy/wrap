// Writes can only land inside the game's CookedPCConsole folder.

mod common;
use common::*;
use std::fs;
use wrap_core::guard::GameDir;
use wrap_core::Error;

fn outside(e: wrap_core::Result<impl std::fmt::Debug>) -> bool {
    matches!(e, Err(Error::OutsideGameDir(_)))
}

#[test]
fn refuses_every_way_out_of_the_folder() {
    let g = FakeGame::new();
    let gd = GameDir::open(&g.cooked).unwrap();
    let before = snapshot(g.root());
    for bad in [
        "../TAGame.upk",
        "..\\TAGame.upk",
        "../../evil.upk",
        "sub/Body.upk",
        "sub\\Body.upk",
        "/tmp/evil.upk",
        "C:\\Windows\\evil.upk",
        "C:evil.upk",
        "..",
        ".",
        "",
        ".upk",
        "evil.upk\0.txt",
        "notes.txt",
        "TAGame.exe",
        &"a".repeat(300),
    ] {
        assert!(outside(gd.write_file(bad, b"x", || Ok(()))), "write accepted: {bad:?}");
        assert!(outside(gd.resolve(bad)), "resolve accepted: {bad:?}");
    }
    assert_eq!(snapshot(g.root()), before, "nothing may have been written anywhere");
}

#[test]
fn accepts_a_plain_package_name() {
    let g = FakeGame::new();
    let gd = GameDir::open(&g.cooked).unwrap();
    gd.write_file("Body_Octane_SF.upk", b"new", || Ok(())).unwrap();
    assert_eq!(g.read("Body_Octane_SF.upk"), b"new");
    // No temp file left behind.
    assert!(fs::read_dir(&g.cooked).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("wrap-tmp")));
}

#[cfg(unix)]
#[test]
fn refuses_symlinks_pointing_outside() {
    let g = FakeGame::new();
    let target = g.root().join("secret.upk");
    fs::write(&target, b"secret").unwrap();
    std::os::unix::fs::symlink(&target, g.cooked.join("Link.upk")).unwrap();
    let gd = GameDir::open(&g.cooked).unwrap();
    assert!(outside(gd.write_file("Link.upk", b"pwned", || Ok(()))));
    assert_eq!(fs::read(&target).unwrap(), b"secret");
}

#[cfg(unix)]
#[test]
fn linked_game_folder_is_resolved_once() {
    // CookedPCConsole itself may be a link (custom installs): it is resolved
    // once, and every write must stay inside the resolved folder.
    let g = FakeGame::new();
    let real = g.cooked.clone();
    let link = g.root().join("LinkedCooked");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let gd = GameDir::open(&link).unwrap();
    assert_eq!(gd.root(), fs::canonicalize(&real).unwrap());
    // Writing through the resolved folder still refuses any way out.
    assert!(outside(gd.write_file("../Link.upk", b"x", || Ok(()))));
}

#[test]
fn a_folder_without_game_files_is_not_a_game_dir() {
    let t = tempfile::tempdir().unwrap();
    let fake = t.path().join("TAGame/CookedPCConsole");
    fs::create_dir_all(&fake).unwrap();
    fs::write(fake.join("TAGame.upk"), b"x").unwrap(); // Engine.upk missing
    assert!(GameDir::open(t.path()).is_err());
    assert!(GameDir::open(t.path().join("elsewhere")).is_err());
}

#[test]
fn backups_cannot_escape_their_folder() {
    let g = FakeGame::new();
    let gd = GameDir::open(&g.cooked).unwrap();
    let mut store = wrap_core::backup::BackupStore::open(g.data.join("backups")).unwrap();
    assert!(store.ensure(&gd, "../../evil.upk").is_err());
    assert!(store.forget("../manifest.upk").is_err());
    assert!(!g.data.join("evil.upk").exists());
}
