//! Commands the UI can call through `invoke`.

use tauri::{AppHandle, Emitter, State};

use crate::autostart;
use crate::settings::{Settings, SettingsStore};
use crate::state::AppState;
use crate::{tray, windows};

/// Event broadcast to all windows after settings are saved. Payload: Settings.
pub const EVENT_SETTINGS_CHANGED: &str = "settings-changed";

#[tauri::command]
pub fn get_settings(store: State<'_, SettingsStore>) -> Settings {
    store.get()
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    store: State<'_, SettingsStore>,
    settings: Settings,
) -> Result<Settings, String> {
    let old = store.get();
    let saved = store.update(settings).map_err(|e| e.to_string())?;

    if old.launch_at_login != saved.launch_at_login {
        autostart::apply(&app, saved.launch_at_login);
    }
    if old.language != saved.language {
        tray::refresh(&app);
        windows::refresh_titles(&app);
    }
    let _ = app.emit(EVENT_SETTINGS_CHANGED, &saved);
    Ok(saved)
}

#[tauri::command]
pub fn get_paused(state: State<'_, AppState>) -> bool {
    state.is_paused()
}

#[tauri::command]
pub fn set_paused(app: AppHandle, paused: bool) {
    tray::set_paused(&app, paused);
}

#[tauri::command]
pub fn open_settings(app: AppHandle) {
    windows::show_settings(&app);
}

#[tauri::command]
pub fn hide_symbols(app: AppHandle) {
    windows::hide_symbols(&app);
}
