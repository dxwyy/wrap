// Veneer — GPL-3.0-only.
// Thin Tauri layer: every command locks the Manager, checks whether the game
// is running, and calls veneer-core. No network code lives here either.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Mutex;
use sysinfo::{ProcessesToUpdate, System};
use tauri::{Manager as _, State};
use tauri_plugin_dialog::DialogExt;
use veneer_core::manager::{GameInfo, Manager, Status, SwapRecord};
use veneer_core::paint::Paint;
use veneer_core::presets::Preset;
use veneer_core::upk::crypto::KeyRing;
use veneer_core::Item;

const GAME_EXE: &str = "RocketLeague.exe";

struct App {
    core: Mutex<Manager>,
    sys: Mutex<System>,
}

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl App {
    fn game_running(&self) -> bool {
        let mut sys = self.sys.lock().unwrap();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        sys.processes().values().any(|p| p.name().eq_ignore_ascii_case(GAME_EXE))
    }

    fn core(&self) -> std::sync::MutexGuard<'_, Manager> {
        self.core.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[tauri::command]
fn get_status(app: State<App>) -> Status {
    let running = app.game_running();
    app.core().status(running)
}

#[tauri::command]
fn list_items(app: State<App>) -> Vec<Item> {
    app.core().items().to_vec()
}

#[tauri::command]
fn detect_game(app: State<App>) -> Res<GameInfo> {
    let mut core = app.core();
    core.detect_game().map_err(err)?;
    Ok(core.status(false).game)
}

#[tauri::command]
async fn choose_game_dir(handle: tauri::AppHandle, app: State<'_, App>) -> Res<Option<GameInfo>> {
    let Some(picked) = handle.dialog().file().set_title("Dossier du jeu (TAGame\\CookedPCConsole)").blocking_pick_folder() else {
        return Ok(None);
    };
    let path: PathBuf = picked.into_path().map_err(err)?;
    let mut core = app.core();
    core.set_game_path(&path).map_err(err)?;
    Ok(Some(core.status(false).game))
}

/// Shows `target_id` instead of `owned_id`, paints it, or both.
#[tauri::command]
fn apply_swap(app: State<App>, owned_id: i64, target_id: Option<i64>, paint: Option<Paint>) -> Res<SwapRecord> {
    let running = app.game_running();
    app.core().apply(owned_id, target_id, paint, running).map_err(err)
}

#[tauri::command]
fn list_paints() -> Vec<Paint> {
    veneer_core::paint::PAINTS.iter().map(|(n, rgb)| Paint { name: n.to_string(), rgb: *rgb }).collect()
}

#[tauri::command]
fn revert_swap(app: State<App>, swap_id: String) -> Res<()> {
    let running = app.game_running();
    app.core().revert_swap(&swap_id, running).map_err(err)
}

#[tauri::command]
fn restore_all(app: State<App>) -> Res<usize> {
    let running = app.game_running();
    app.core().restore_all(running).map_err(err)
}

#[tauri::command]
fn dismiss_changes(app: State<App>) -> Res<usize> {
    app.core().dismiss_changes().map_err(err)
}

#[tauri::command]
fn list_presets(app: State<App>) -> Vec<Preset> {
    app.core().presets.list().to_vec()
}

#[tauri::command]
fn save_preset(app: State<App>, name: String) -> Res<Preset> {
    app.core().save_preset(&name).map_err(err)
}

#[tauri::command]
fn apply_preset(app: State<App>, preset_id: String) -> Res<usize> {
    let running = app.game_running();
    let (ok, errors) = app.core().apply_preset(&preset_id, running).map_err(err)?;
    if !errors.is_empty() {
        return Err(format!("{ok} swap(s) appliqué(s), {} en échec : {}", errors.len(), errors.join(" ; ")));
    }
    Ok(ok)
}

#[tauri::command]
fn delete_preset(app: State<App>, preset_id: String) -> Res<()> {
    app.core().presets.delete(&preset_id).map_err(err)
}

#[tauri::command]
async fn export_preset(handle: tauri::AppHandle, app: State<'_, App>, preset_id: String) -> Res<Option<String>> {
    let (json, name) = {
        let core = app.core();
        let name = core.presets.get(&preset_id).map(|p| p.name.clone()).unwrap_or_else(|| "preset".into());
        (core.export_preset(&preset_id).map_err(err)?, name)
    };
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
    let Some(dest) = handle
        .dialog()
        .file()
        .add_filter("Preset Veneer", &["json"])
        .set_file_name(format!("{}.veneer.json", safe.trim()))
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = dest.into_path().map_err(err)?;
    std::fs::write(&path, json).map_err(err)?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
async fn import_preset(handle: tauri::AppHandle, app: State<'_, App>) -> Res<Option<Preset>> {
    let Some(src) = handle.dialog().file().add_filter("Preset Veneer", &["json"]).blocking_pick_file() else {
        return Ok(None);
    };
    let path = src.into_path().map_err(err)?;
    if std::fs::metadata(&path).map_err(err)?.len() > 1024 * 1024 {
        return Err("Fichier trop gros pour être un preset.".into());
    }
    let text = std::fs::read_to_string(&path).map_err(err)?;
    app.core().import_preset(&text).map(Some).map_err(err)
}

/// Pictures for the given items, read from the install (never downloaded).
/// Runs off the main thread and without holding the lock.
#[tauri::command]
async fn get_thumbnails(app: State<'_, App>, ids: Vec<i64>) -> Res<std::collections::HashMap<i64, Option<String>>> {
    let (thumbs, items) = {
        let core = app.core();
        let items: Vec<Item> = ids.iter().take(200).filter_map(|id| core.item(*id).ok().cloned()).collect();
        (core.thumbs(), items)
    };
    let Some(thumbs) = thumbs else { return Ok(ids.into_iter().map(|i| (i, None)).collect()) };
    tauri::async_runtime::spawn_blocking(move || {
        items.iter().map(|it| (it.id, thumbs.png(it).map(|p| veneer_core::thumbs::data_url(&p)))).collect()
    })
    .await
    .map_err(err)
}

#[tauri::command]
fn open_backup_dir(app: State<App>) -> Res<()> {
    let dir = app.core().backup_dir().to_path_buf();
    let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(opener).arg(dir).spawn().map(|_| ()).map_err(err)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let items = veneer_core::load_items(veneer_core::BUNDLED_ITEMS)?;
            let keys = KeyRing::load(veneer_core::BUNDLED_KEYS, veneer_core::BUNDLED_KEYS_MAP);
            let mut core = Manager::open(data_dir, items, keys)?;
            let _ = core.ensure_game();
            let sys = System::new().map_err(|e| format!("process list: {e}"))?;
            app.manage(App { core: Mutex::new(core), sys: Mutex::new(sys) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            list_items,
            detect_game,
            choose_game_dir,
            apply_swap,
            revert_swap,
            restore_all,
            dismiss_changes,
            list_presets,
            save_preset,
            apply_preset,
            delete_preset,
            export_preset,
            import_preset,
            open_backup_dir,
            get_thumbnails,
            list_paints,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Veneer");
}
