// Wrap — GPL-3.0-only.
// Thin Tauri layer: every command locks the Manager, checks whether the game
// is running, and calls wrap-core. The only network access is update.rs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod update;

use std::path::PathBuf;
use std::sync::Mutex;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{Manager as _, State};
use tauri_plugin_dialog::DialogExt;
use wrap_core::manager::{GameInfo, Manager, Status, SwapRecord};
use wrap_core::paint::Paint;
use wrap_core::decal::CustomDecal;
use wrap_core::presets::Preset;
use wrap_core::upk::crypto::KeyRing;
use wrap_core::Item;

const GAME_EXE: &str = "RocketLeague.exe";
/// Invitations to Wrap's Discord: its welcome channel, and its bug channel.
const DISCORD: &str = "https://discord.gg/7ytyB7h2Td";
const DISCORD_BUGS: &str = "https://discord.gg/RNYxMVxjub";

struct App {
    core: Mutex<Manager>,
    sys: Mutex<System>,
    /// Ball picture chosen and shown, not applied yet: PNG and name.
    skin: Mutex<Option<(Vec<u8>, String)>>,
    /// Same for a decal, with the file it was read from.
    decal: Mutex<Option<(PathBuf, CustomDecal)>>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PickedDecal {
    name: String,
    /// Every decal of the file, and the one shown.
    names: Vec<String>,
    which: usize,
    body_id: i64,
    skin_id: i64,
    picture: String,
}

#[derive(serde::Serialize)]
struct Picked {
    name: String,
    picture: String,
}

#[derive(serde::Serialize)]
struct Ball {
    mesh: wrap_core::mesh::Mesh,
    picture: String,
}

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl App {
    fn game_running(&self) -> bool {
        let mut sys = self.sys.lock().unwrap();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        sys.processes().values().any(|p| p.name().eq_ignore_ascii_case(GAME_EXE))
    }

    fn core(&self) -> std::sync::MutexGuard<'_, Manager> {
        self.core.lock().unwrap_or_else(|e| e.into_inner())
    }
}

// Off the window's thread, like everything that may wait for a long write:
// the window would freeze otherwise.
#[tauri::command]
async fn get_status(app: State<'_, App>) -> Res<Status> {
    let running = app.game_running();
    Ok(app.core().status(running))
}

#[tauri::command(async)]
fn list_items(app: State<App>) -> Vec<Item> {
    app.core().items().to_vec()
}

#[tauri::command(async)]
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
#[tauri::command(async)]
fn apply_swap(app: State<App>, owned_id: i64, target_id: Option<i64>, paint: Option<Paint>) -> Res<SwapRecord> {
    app.core().apply(owned_id, target_id, paint, false).map_err(err)
}

/// Puts a picture chosen by the user on the standard ball: a PNG, or the
/// item.json of a custom texture pack. Returns None when the user cancels.
#[tauri::command]
async fn pick_ball_skin(handle: tauri::AppHandle, app: State<'_, App>) -> Res<Option<Picked>> {
    let Some(src) = handle.dialog().file().set_title("Texture du ballon").add_filter("Texture (PNG) ou item.json", &["png", "json"]).blocking_pick_file() else {
        return Ok(None);
    };
    let path = src.into_path().map_err(err)?;
    let (png, name) = wrap_core::texture::load_skin(&path).map_err(err)?;
    let small = wrap_core::texture::read_png(&png).and_then(|img| wrap_core::texture::preview_png(&img)).map_err(err)?;
    *app.skin.lock().unwrap() = Some((png, name.clone()));
    Ok(Some(Picked { name, picture: wrap_core::thumbs::data_url(&small) }))
}

/// Puts the picture just chosen on the ball.
#[tauri::command]
async fn apply_ball_skin(app: State<'_, App>) -> Res<SwapRecord> {
    let (png, name) = app.skin.lock().unwrap().clone().ok_or("Choisis d'abord une image.")?;
    let rec = app.core().apply_ball_skin(&png, &name, false).map_err(err)?;
    *app.skin.lock().unwrap() = None;
    Ok(rec)
}

/// Shape and present picture of the ball, read from the user's game.
#[tauri::command]
async fn ball_model(app: State<'_, App>) -> Res<Ball> {
    let (mesh, png) = app.core().ball().map_err(err)?;
    Ok(Ball { mesh, picture: wrap_core::thumbs::data_url(&png) })
}

/// Reads a custom decal the user picks, or decal number `which` of the file
/// picked before.
#[tauri::command]
async fn pick_decal(handle: tauri::AppHandle, app: State<'_, App>, which: Option<usize>) -> Res<Option<PickedDecal>> {
    let known = app.decal.lock().unwrap().as_ref().map(|d| d.0.clone()).filter(|_| which.is_some());
    let path = match known {
        Some(path) => path,
        None => match handle.dialog().file().set_title("Décal perso (le fichier .json)").add_filter("Décal (.json)", &["json"]).blocking_pick_file() {
            Some(src) => src.into_path().map_err(err)?,
            None => return Ok(None),
        },
    };
    let which = which.unwrap_or(0);
    let (decal, names) = CustomDecal::load(&path, which).map_err(err)?;
    let small = decal.picture().and_then(|img| wrap_core::texture::preview_png(&img)).map_err(err)?;
    let picked = PickedDecal { name: decal.name.clone(), names, which, body_id: decal.body_id, skin_id: decal.skin_id, picture: wrap_core::thumbs::data_url(&small) };
    *app.decal.lock().unwrap() = Some((path, decal));
    Ok(Some(picked))
}

/// Shows the decal just picked in place of the decal `owned_id`.
#[tauri::command]
async fn apply_decal(app: State<'_, App>, owned_id: i64) -> Res<SwapRecord> {
    let decal = app.decal.lock().unwrap().as_ref().map(|d| d.1.clone()).ok_or("Choisis d'abord un décal.")?;
    app.core().apply_decal(owned_id, &decal, false).map_err(err)
}

/// Shape of a car, read from the user's game.
#[tauri::command]
async fn car_model(app: State<'_, App>, body_id: i64) -> Res<wrap_core::mesh::Mesh> {
    app.core().car(body_id).map_err(err)
}

/// Makes every swap again. Returns how many worked and what failed.
#[tauri::command]
async fn redo_swaps(app: State<'_, App>) -> Res<(usize, Vec<String>)> {
    let running = app.game_running();
    app.core().redo_swaps(running).map_err(err)
}

/// Title bar colour; anything but "light" or "dark" follows Windows.
#[tauri::command]
fn set_theme(window: tauri::WebviewWindow, theme: String) -> Res<()> {
    let theme = match theme.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    };
    window.set_theme(theme).map_err(err)
}

#[tauri::command]
fn list_paints() -> Vec<Paint> {
    wrap_core::paint::PAINTS.iter().map(|(n, rgb)| Paint { name: n.to_string(), rgb: *rgb }).collect()
}

/// Puts a logo behind the boost gauge and colours its bar. `png` is base64: the page turns any
/// picture the user picks into a PNG.
#[tauri::command]
async fn apply_gauge(app: State<'_, App>, name: String, png: Option<String>, color: Option<[u8; 3]>) -> Res<SwapRecord> {
    let png = png.map(|p| wrap_core::texture::from_base64(&p)).transpose().map_err(err)?;
    app.core().apply_gauge(png.as_deref(), &name, color, false).map_err(err)
}

#[tauri::command]
async fn gauge_picture(app: State<'_, App>) -> Res<String> {
    app.core().gauge_picture().map(|png| wrap_core::thumbs::data_url(&png)).map_err(err)
}

/// Shows `custom` in place of the player title `owned`, in neon.
#[tauri::command]
async fn apply_title(app: State<'_, App>, owned: String, custom: String, color: [u8; 3]) -> Res<()> {
    let running = app.game_running();
    app.core().apply_title(&owned, &custom, color, running).map_err(err)
}

#[tauri::command]
async fn revert_swap(app: State<'_, App>, swap_id: String) -> Res<()> {
    app.core().revert_swap(&swap_id, false).map_err(err)
}

#[tauri::command]
async fn restore_all(app: State<'_, App>) -> Res<usize> {
    app.core().restore_all(false).map_err(err)
}

#[tauri::command(async)]
fn dismiss_changes(app: State<App>) -> Res<usize> {
    app.core().dismiss_changes().map_err(err)
}

#[tauri::command(async)]
fn list_presets(app: State<App>) -> Vec<Preset> {
    app.core().presets.list().to_vec()
}

#[tauri::command(async)]
fn save_preset(app: State<App>, name: String) -> Res<Preset> {
    app.core().save_preset(&name).map_err(err)
}

#[tauri::command(async)]
fn apply_preset(app: State<App>, preset_id: String) -> Res<usize> {
    let (ok, errors) = app.core().apply_preset(&preset_id, false).map_err(err)?;
    if !errors.is_empty() {
        return Err(format!("{ok} swap(s) appliqué(s), {} en échec : {}", errors.len(), errors.join(" ; ")));
    }
    Ok(ok)
}

#[tauri::command(async)]
fn delete_preset(app: State<App>, preset_id: String) -> Res<()> {
    app.core().presets.delete(&preset_id).map_err(err)
}

#[tauri::command(async)]
fn preset_code(app: State<App>, preset_id: String) -> Res<String> {
    app.core().preset_code(&preset_id).map_err(err)
}

#[tauri::command(async)]
fn import_code(app: State<App>, code: String) -> Res<Preset> {
    app.core().import_preset(&code).map_err(err)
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
        .add_filter("Preset Wrap", &["json"])
        .set_file_name(format!("{}.wrap.json", safe.trim()))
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
    let Some(src) = handle.dialog().file().add_filter("Preset Wrap", &["json"]).blocking_pick_file() else {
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
/// Returns paths of cached PNGs; the page loads them through Tauri's local
/// asset protocol, so no image data sits in JavaScript memory.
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
        items.iter().map(|it| (it.id, thumbs.file(it).map(|p| p.display().to_string()))).collect()
    })
    .await
    .map_err(err)
}

#[tauri::command(async)]
fn open_backup_dir(app: State<App>) -> Res<()> {
    let dir = app.core().backup_dir().to_path_buf();
    open(dir)
}

/// Opens the invitation in the browser. Wrap itself sends nothing.
#[tauri::command]
fn open_discord(bugs: bool) -> Res<()> {
    open(if bugs { DISCORD_BUGS } else { DISCORD })
}

/// Opens a folder or a page with the system's own app.
fn open(what: impl AsRef<std::ffi::OsStr>) -> Res<()> {
    let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(opener).arg(what).spawn().map(|_| ()).map_err(err)
}

/// Wrap often stays open during a match. While its window is not the one in
/// use, the web view is asked to give its memory back to the game.
#[cfg(windows)]
fn spare_memory(window: &tauri::Window, spare: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL};
    use windows_core::Interface;
    let level = if spare { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
    let Some(page) = window.app_handle().get_webview_window(window.label()) else { return };
    let _ = page.with_webview(move |view| unsafe {
        // Older web views do not have it: nothing happens then.
        if let Ok(view) = view.controller().CoreWebView2().and_then(|v| v.cast::<ICoreWebView2_19>()) {
            let _ = view.SetMemoryUsageTargetLevel(level);
        }
    });
}

/// The page can die on its own (a fault of the web view, seen once in testing)
/// and would leave a dead window: open it again. Nothing is lost, everything
/// that matters is on this side.
#[cfg(windows)]
fn revive_page(app: &tauri::App) {
    use webview2_com::{Microsoft::Web::WebView2::Win32::*, ProcessFailedEventHandler};
    let Some(page) = app.get_webview_window("main") else { return };
    let _ = page.with_webview(|view| unsafe {
        let Ok(view) = view.controller().CoreWebView2() else { return };
        let handler = ProcessFailedEventHandler::create(Box::new(|view, args| {
            let (Some(view), Some(args)) = (view, args) else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            args.ProcessFailedKind(&mut kind)?;
            if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                view.Reload()?;
            }
            Ok(())
        }));
        let _ = view.add_ProcessFailed(&handler, &mut 0);
    });
}

#[cfg(not(windows))]
fn spare_memory(_: &tauri::Window, _: bool) {}
#[cfg(not(windows))]
fn revive_page(_: &tauri::App) {}

fn main() {
    tauri::Builder::default()
        // First of all: two Wraps would each keep their own list of swaps, and
        // the second would back up files the first has changed.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(used) = event {
                spare_memory(window, !used);
            }
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let items = wrap_core::load_items(wrap_core::BUNDLED_ITEMS)?;
            let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
            let mut core = Manager::open(data_dir, items, keys)?;
            let _ = core.ensure_game();
            let sys = System::new().map_err(|e| format!("process list: {e}"))?;
            app.manage(update::Notice::default());
            app.manage(App { core: Mutex::new(core), sys: Mutex::new(sys), skin: Mutex::default(), decal: Mutex::default() });
            revive_page(app);
            update::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            list_items,
            detect_game,
            choose_game_dir,
            apply_swap,
            pick_ball_skin,
            apply_ball_skin,
            ball_model,
            pick_decal,
            apply_decal,
            car_model,
            redo_swaps,
            preset_code,
            import_code,
            apply_title,
            apply_gauge,
            gauge_picture,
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
            open_discord,
            get_thumbnails,
            list_paints,
            set_theme,
            update::update_status,
            update::open_release_page,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Wrap")
        .run(|app, event| {
            // Closing the window waits for the change being written, and lets
            // no other one start.
            if let (tauri::RunEvent::ExitRequested { .. }, Some(state)) = (event, app.try_state::<App>()) {
                std::mem::forget(state.core());
            }
        });
}
