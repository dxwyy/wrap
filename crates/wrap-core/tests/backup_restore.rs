// Backup and restore: every change is undoable, and a restore never writes
// something unverified or outdated into the game.

mod common;
use common::*;
use std::fs;
use wrap_core::backup::BackupStore;
use wrap_core::guard::GameDir;
use wrap_core::manager::{Manager, SwapState};
use wrap_core::upk::crypto::{decrypt_ecb, find_valid_key};
use wrap_core::upk::parser;
use wrap_core::{sha256_hex, Error};

fn manager(g: &FakeGame) -> Manager {
    let mut m = Manager::open(&g.data, items(), keyring()).unwrap();
    m.set_game_path(&g.cooked).unwrap();
    m
}

/// Names stored in a package, decrypted with `key`.
fn names_of(file: &[u8], key: &[u8; 32]) -> Vec<String> {
    let (s, m) = parser::parse_prefix(file).unwrap();
    let start = s.name_offset as usize;
    let len = ((s.total_header_size - m.garbage_size - s.name_offset) as usize).div_ceil(16) * 16;
    let enc = &file[start..start + len];
    assert!(find_valid_key(enc, s.depends_offset, m.compressed_chunks_offset, &[*key]).is_some(), "wrong key for output");
    let plain = decrypt_ecb(key, enc);
    parser::parse_name_table(&plain, 0, s.name_count).unwrap().into_iter().map(|n| n.name).collect()
}

#[test]
fn swap_writes_renamed_package_encrypted_with_owned_key() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    let original = g.read("Body_Octane_SF.upk");
    let rec = m.apply_swap(1, 2, false).unwrap();
    assert_eq!(rec.file, "Body_Octane_SF.upk");

    let now = g.read("Body_Octane_SF.upk");
    assert_ne!(now, original);
    assert_eq!(sha256_hex(&now), rec.sha256_written);
    // Fennec's content now answers to Octane's names, with Octane's key.
    let names = names_of(&now, &KEY_OCTANE);
    assert!(names.contains(&"Body_Octane".to_string()), "{names:?}");
    assert!(!names.contains(&"Body_Fennec".to_string()), "{names:?}");
    assert!(now.ends_with(b"Body_Fennec_SF.upk"), "body must come from the donor");
    // The donor itself is untouched.
    assert_eq!(names_of(&g.read("Body_Fennec_SF.upk"), &KEY_FENNEC)[1], "Body_Fennec");
}

#[test]
fn names_of_different_length_are_rebuilt() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    m.apply_swap(1, 3, false).unwrap(); // Dominus (12 chars) onto Octane (11)
    let names = names_of(&g.read("Body_Octane_SF.upk"), &KEY_OCTANE);
    assert!(names.contains(&"Body_Octane".to_string()), "{names:?}");
    assert!(names.contains(&"Body_Octane_SF".to_string()), "{names:?}");
}

#[test]
fn backup_holds_the_original_with_its_hash() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    let original = g.read("Body_Octane_SF.upk");
    m.apply_swap(1, 2, false).unwrap();
    let store = BackupStore::open(g.data.join("backups")).unwrap();
    let entry = store.entry("Body_Octane_SF.upk").unwrap();
    assert_eq!(entry.sha256, sha256_hex(&original));
    assert_eq!(store.original("Body_Octane_SF.upk").unwrap(), original);
}

#[test]
fn revert_restores_byte_for_byte_and_drops_backup() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    let before = snapshot(&g.cooked);
    let rec = m.apply_swap(1, 2, false).unwrap();
    m.revert_swap(&rec.id, false).unwrap();
    assert_eq!(snapshot(&g.cooked), before);
    assert!(m.status(false).swaps.is_empty());
    assert!(!g.data.join("backups/Body_Octane_SF.upk").exists());
}

#[test]
fn reswapping_keeps_the_true_original() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    let original = g.read("Body_Octane_SF.upk");
    m.apply_swap(1, 2, false).unwrap();
    m.apply_swap(1, 3, false).unwrap(); // change of mind: Dominus instead
    assert_eq!(m.status(false).swaps.len(), 1);
    m.restore_all(false).unwrap();
    assert_eq!(g.read("Body_Octane_SF.upk"), original);
}

#[test]
fn donor_that_is_itself_swapped_is_read_from_its_backup() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    m.apply_swap(2, 3, false).unwrap(); // Fennec now looks like Dominus
    m.apply_swap(1, 2, false).unwrap(); // Octane should look like the real Fennec
    assert!(g.read("Body_Octane_SF.upk").ends_with(b"Body_Fennec_SF.upk"));
}

#[test]
fn restore_all_brings_every_file_back() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    let before = snapshot(&g.cooked);
    m.apply_swap(1, 2, false).unwrap();
    m.apply_swap(3, 2, false).unwrap();
    assert_eq!(m.restore_all(false).unwrap(), 2);
    assert_eq!(snapshot(&g.cooked), before);
}

#[test]
fn nothing_is_written_while_the_game_runs() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    let rec = m.apply_swap(1, 2, false).unwrap();
    let during = snapshot(&g.cooked);
    assert!(matches!(m.apply_swap(3, 2, true), Err(Error::GameRunning)));
    assert!(matches!(m.revert_swap(&rec.id, true), Err(Error::GameRunning)));
    assert!(matches!(m.restore_all(true), Err(Error::GameRunning)));
    assert_eq!(snapshot(&g.cooked), during);
}

#[test]
fn game_update_is_detected_and_old_backup_is_not_written_back() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    m.apply_swap(1, 2, false).unwrap();
    // The launcher installs a new version of the file.
    let updated = fake_package(&["None", "Body_Octane", "Body_Octane_SF", "Core", "NewStuff"], &KEY_OCTANE, b"v2");
    fs::write(g.cooked.join("Body_Octane_SF.upk"), &updated).unwrap();

    let st = m.status(false);
    assert_eq!(st.changed_files, vec!["Body_Octane_SF.upk".to_string()]);
    assert_eq!(st.swaps[0].state, SwapState::Overwritten);
    // Swapping on top of a stale record is refused.
    assert!(m.apply_swap(1, 3, false).is_err());

    m.restore_all(false).unwrap();
    assert_eq!(g.read("Body_Octane_SF.upk"), updated, "the newer file must stay");
    assert!(m.status(false).swaps.is_empty());
}

#[test]
fn launcher_repair_is_detected_as_reverted() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    let original = g.read("Body_Octane_SF.upk");
    m.apply_swap(1, 2, false).unwrap();
    fs::write(g.cooked.join("Body_Octane_SF.upk"), &original).unwrap();
    assert_eq!(m.status(false).swaps[0].state, SwapState::Reverted);
    assert_eq!(m.dismiss_changes().unwrap(), 1);
    assert!(m.status(false).swaps.is_empty());
    assert_eq!(g.read("Body_Octane_SF.upk"), original);
}

#[test]
fn corrupted_backup_is_refused_and_game_left_as_is() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    let rec = m.apply_swap(1, 2, false).unwrap();
    fs::write(g.data.join("backups/Body_Octane_SF.upk"), b"tampered").unwrap();
    let during = snapshot(&g.cooked);
    assert!(matches!(m.revert_swap(&rec.id, false), Err(Error::BackupCorrupt(_))));
    assert_eq!(snapshot(&g.cooked), during);
    assert_eq!(m.status(false).swaps.len(), 1, "the swap stays listed until it can be undone");
}

#[test]
fn state_survives_a_restart() {
    let g = FakeGame::new();
    let original = g.read("Body_Octane_SF.upk");
    {
        let mut m = manager(&g);
        m.apply_swap(1, 2, false).unwrap();
    }
    let mut m = Manager::open(&g.data, items(), keyring()).unwrap();
    assert_eq!(m.status(false).swaps.len(), 1);
    m.restore_all(false).unwrap();
    assert_eq!(g.read("Body_Octane_SF.upk"), original);
}

#[test]
fn orphan_backup_of_an_untouched_file_is_cleaned_on_start() {
    let g = FakeGame::new();
    let gd = GameDir::open(&g.cooked).unwrap();
    {
        let m = manager(&g);
        drop(m.status(false));
        let mut store = BackupStore::open(g.data.join("backups")).unwrap();
        store.ensure(&gd, "Body_Fennec_SF.upk").unwrap(); // crash before the swap was recorded
    }
    let _m = Manager::open(&g.data, items(), keyring()).unwrap();
    let store = BackupStore::open(g.data.join("backups")).unwrap();
    assert!(store.entry("Body_Fennec_SF.upk").is_none());
}

#[test]
fn bad_requests_change_nothing() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    let before = snapshot(g.root());
    assert!(m.apply_swap(1, 5, false).is_err(), "different categories");
    assert!(m.apply_swap(1, 1, false).is_err(), "same item");
    assert!(m.apply_swap(4, 1, false).is_err(), "owned file missing");
    assert!(m.apply_swap(1, 999, false).is_err(), "unknown item");
    assert!(m.apply_swap(6, 1, false).is_err(), "package name with ..");
    assert!(m.apply_swap(7, 2, false).is_err(), "car bodies are refused");
    assert_eq!(snapshot(g.root()), before);
}

#[test]
fn presets_save_apply_export_import() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    m.apply_swap(1, 2, false).unwrap();
    let p = m.save_preset("Soirée").unwrap();
    m.restore_all(false).unwrap();
    let (ok, errs) = m.apply_preset(&p.id, false).unwrap();
    assert_eq!((ok, errs.len()), (1, 0));
    let json = m.export_preset(&p.id).unwrap();
    assert!(json.contains("\"Octane\"") && json.contains("wrap-preset"));
    let back = m.import_preset(&json).unwrap();
    assert_eq!(back.swaps, p.swaps);
    assert!(m.import_preset(&json.replace("\"targetId\": 2", "\"targetId\": 5")).is_err(), "category mismatch refused");
}

#[test]
fn paint_on_an_item_without_colours_writes_nothing() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    let before = snapshot(&g.cooked);
    let pink = wrap_core::paint::Paint { name: "Pink".into(), rgb: [242, 108, 180] };
    assert!(m.apply(1, None, Some(pink), false).is_err(), "fake packages hold no colour");
    assert!(m.apply(1, None, None, false).is_err(), "nothing to do");
    assert_eq!(snapshot(&g.cooked), before, "game untouched");
    let left: Vec<_> = fs::read_dir(g.data.join("backups")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".upk")).collect();
    assert!(left.is_empty(), "no backup left behind");
    assert!(m.status(false).swaps.is_empty());
}

#[test]
fn damaged_save_files_never_stop_wrap_nor_lose_the_original() {
    for file in ["state.json", "presets.json", "backups/manifest.json"] {
        for damage in [&b""[..], &[0; 40], b"{\"swaps\": 12}"] {
            let g = FakeGame::new();
            let original = g.read("Body_Octane_SF.upk");
            {
                let mut m = manager(&g);
                m.apply_swap(1, 2, false).unwrap();
                m.save_preset("Mine").unwrap();
            }
            fs::write(g.data.join(file), damage).unwrap();
            let mut m = Manager::open(&g.data, items(), keyring()).unwrap();
            assert_eq!((m.status(false).swaps.len(), m.presets.list().len()), (1, 1), "{file}");
            m.restore_all(false).unwrap();
            assert_eq!(g.read("Body_Octane_SF.upk"), original, "{file}");
        }
    }
}

#[test]
fn a_lost_backup_list_is_made_again_from_the_backups() {
    let g = FakeGame::new();
    let original = g.read("Body_Octane_SF.upk");
    manager(&g).apply_swap(1, 2, false).unwrap();
    for list in ["manifest.json", "manifest.copy.json"] {
        fs::remove_file(g.data.join("backups").join(list)).unwrap();
    }
    let mut m = Manager::open(&g.data, items(), keyring()).unwrap();
    m.restore_all(false).unwrap();
    assert_eq!(g.read("Body_Octane_SF.upk"), original);
}

/// A damaged game file is refused: it neither stops Wrap nor asks for more
/// memory than a package can need.
#[test]
fn damaged_packages_are_refused() {
    use wrap_core::upk::{edit::EditPackage, package::Package};
    let good = fake_package(&["None", "Body_Octane", "Core"], &KEY_OCTANE, b"body");
    for at in 0..good.len() {
        for value in [0, 0x7f, 0x80, 0xff] {
            let mut bad = good.clone();
            bad[at] = value;
            let _ = EditPackage::open(&bad, &[KEY_OCTANE]).map(|p| p.write());
            let _ = Package::open(&bad, "Body_Octane_SF.upk", &keyring());
        }
        let _ = EditPackage::open(&good[..at], &[KEY_OCTANE]);
    }
}

/// Makes every write to `name` fail, as when the game holds the file.
fn lock(g: &FakeGame, name: &str) -> std::path::PathBuf {
    let in_the_way = g.cooked.join(format!("{name}.wrap-tmp.upk"));
    fs::create_dir(&in_the_way).unwrap();
    in_the_way
}

#[test]
fn a_refused_write_never_costs_the_original() {
    for undo in ["forget", "redo", "revert"] {
        let g = FakeGame::new();
        let before = snapshot(&g.cooked);
        let mut m = manager(&g);
        let locked = lock(&g, "Body_Octane_SF.upk");
        m.apply_swap(1, 2, false).unwrap_err();
        assert!(m.status(false).swaps.is_empty(), "nothing done, nothing listed");
        fs::remove_dir(&locked).unwrap();

        m.apply_swap(1, 2, false).unwrap();
        lock(&g, "Body_Octane_SF.upk");
        m.apply_swap(1, 3, false).unwrap_err();
        let s = m.status(false);
        assert_eq!((s.swaps[0].target.id, s.swaps[0].state), (2, SwapState::Active), "still the first swap");
        fs::remove_dir(&locked).unwrap();
        match undo {
            "forget" => assert_eq!(m.dismiss_changes().unwrap(), 0),
            "redo" => assert_eq!(m.redo_swaps(false).unwrap(), (1, vec![])),
            _ => m.revert_swap(&s.swaps[0].id, false).unwrap(),
        }
        m.restore_all(false).unwrap();
        assert_eq!(snapshot(&g.cooked), before, "{undo}");
    }
}

#[test]
fn an_unplugged_drive_is_not_a_game_update() {
    let g = FakeGame::new();
    let before = snapshot(&g.cooked);
    let mut m = manager(&g);
    let id = m.apply_swap(1, 2, false).unwrap().id;
    let (here, away) = (g.root().join("rocketleague"), g.root().join("away"));
    fs::rename(&here, &away).unwrap();
    // Unplugged while Wrap runs, then before it starts.
    for mut m in [m, Manager::open(&g.data, items(), keyring()).unwrap()] {
        assert!(m.status(false).changed_files.is_empty());
        assert!(m.dismiss_changes().is_err() && m.redo_swaps(false).is_err() && m.revert_swap(&id, false).is_err());
        assert_eq!(m.status(false).swaps.len(), 1);
    }
    fs::rename(&away, &here).unwrap();
    let mut m = Manager::open(&g.data, items(), keyring()).unwrap();
    m.restore_all(false).unwrap();
    assert_eq!(snapshot(&g.cooked), before);
}

#[test]
fn a_file_the_game_removed_can_be_forgotten() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    m.apply_swap(1, 2, false).unwrap();
    fs::remove_file(g.cooked.join("Body_Octane_SF.upk")).unwrap();
    assert_eq!(m.dismiss_changes().unwrap(), 1);
}

#[test]
fn swaps_that_cannot_be_redone_stay_listed() {
    let g = FakeGame::new();
    let mut m = manager(&g);
    m.apply_swap(1, 2, false).unwrap();
    let updated = fake_package(&["None", "Body_Octane", "Body_Octane_SF", "Core"], &KEY_OCTANE, b"v2");
    fs::write(g.cooked.join("Body_Octane_SF.upk"), &updated).unwrap();
    let locked = lock(&g, "Body_Octane_SF.upk");
    let (ok, errors) = m.redo_swaps(false).unwrap();
    assert_eq!((ok, errors.len()), (0, 1));
    assert_eq!(m.status(false).swaps[0].state, SwapState::Overwritten, "still offered");
    fs::remove_dir(&locked).unwrap();
    assert_eq!(m.redo_swaps(false).unwrap(), (1, vec![]));
    m.restore_all(false).unwrap();
    assert_eq!(g.read("Body_Octane_SF.upk"), updated, "the new original comes back");
}

#[test]
fn half_written_files_are_removed_on_start() {
    let g = FakeGame::new();
    drop(manager(&g));
    let before = snapshot(&g.cooked);
    fs::write(g.cooked.join("Body_Octane_SF.upk.wrap-tmp.upk"), b"half").unwrap();
    Manager::open(&g.data, items(), keyring()).unwrap();
    assert_eq!(snapshot(&g.cooked), before);
}
