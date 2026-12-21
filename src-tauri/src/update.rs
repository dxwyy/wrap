// Wrap — GPL-3.0-only.
//! Automatic updates, the only network access in Wrap.
//!
//! At start, Wrap reads one small file from its own GitHub releases. When a
//! newer version exists, it downloads the installer from there, checks its
//! signature against the public key in tauri.conf.json, installs it and
//! restarts. Nothing about the user or the game is sent. Any failure (no
//! internet, GitHub down) is silent: Wrap just keeps working.

use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager as _, State};
use tauri_plugin_updater::UpdaterExt;

const RELEASES: &str = "https://github.com/dxwyy/wrap/releases/latest";

#[derive(Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// "", "downloading", "installing", "available" (portable) or "failed".
    pub state: &'static str,
    pub version: String,
}

#[derive(Default)]
pub struct Notice(Mutex<Info>);

fn set(app: &AppHandle, state: &'static str, version: &str) {
    *app.state::<Notice>().0.lock().unwrap_or_else(|e| e.into_inner()) = Info { state, version: version.into() };
}

/// The installer puts uninstall.exe next to Wrap; the portable exe has none
/// and cannot replace itself, so it only announces the new version.
fn installed() -> bool {
    std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("uninstall.exe").is_file())).unwrap_or(false)
}

pub fn start(app: AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let Ok(updater) = app.updater() else { return };
        let Ok(Some(update)) = updater.check().await else { return };
        let version = update.version.clone();
        if !installed() {
            return set(&app, "available", &version);
        }
        set(&app, "downloading", &version);
        // The signature is checked here, before anything is run.
        let Ok(bytes) = update.download(|_, _| {}, || {}).await else { return set(&app, "failed", &version) };
        set(&app, "installing", &version);
        // Hold the lock so no swap is half written when Wrap closes.
        let state = app.state::<crate::App>();
        let _busy = state.core();
        if update.install(bytes).is_err() {
            set(&app, "failed", &version);
        }
    });
}

#[tauri::command]
pub fn update_status(notice: State<Notice>) -> Info {
    notice.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Opens Wrap's own release page in the browser.
#[tauri::command]
pub fn open_release_page() -> Result<(), String> {
    let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(opener).arg(RELEASES).spawn().map(|_| ()).map_err(|e| e.to_string())
}
