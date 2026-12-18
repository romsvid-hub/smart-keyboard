//! Launch at login, driven by `Settings::launch_at_login`.
//!
//! Debug builds never touch the login items: otherwise every `tauri dev`
//! run would register the temporary debug binary to start with the system.

use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::settings::SettingsStore;

/// Makes the OS state match the saved setting. Called on startup.
pub fn sync(app: &AppHandle) {
    let wanted = app.state::<SettingsStore>().get().launch_at_login;
    apply(app, wanted);
}

pub fn apply(app: &AppHandle, enabled: bool) {
    if cfg!(debug_assertions) {
        eprintln!("[autostart] skipped in debug build (wanted: {enabled})");
        return;
    }
    let manager = app.autolaunch();
    let current = manager.is_enabled().unwrap_or(!enabled);
    if current == enabled {
        return;
    }
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    if let Err(e) = result {
        eprintln!("[autostart] failed to set {enabled}: {e}");
    }
}
