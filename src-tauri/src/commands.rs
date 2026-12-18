//! Commands the UI can call through `invoke`.

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::autostart;
use crate::permissions;
use crate::recent::{self, RecentStore};
use crate::settings::{Settings, SettingsStore};
use crate::state::AppState;
use crate::text_replacer::{self, PasteError};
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

// ---------- Symbols (stage 3) ----------

/// What happened after a click on a symbol.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SymbolOutcome {
    /// Copied to the clipboard (copy mode).
    Copied,
    /// Pasted into the previously active app.
    Pasted,
    /// Paste mode, but macOS Accessibility is not granted: copied instead.
    CopiedNeedsPermission,
    /// Paste mode, but there was no app to paste into: copied instead.
    CopiedNoTarget,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolResult {
    pub outcome: SymbolOutcome,
    pub recent: Vec<String>,
}

/// Event broadcast when the recent list changes. Payload: Vec<String>.
pub const EVENT_RECENT_CHANGED: &str = "recent-changed";

fn remember_recent(app: &AppHandle, symbol: &str) -> Vec<String> {
    let store = app.state::<RecentStore>();
    let recent = store.push(symbol).unwrap_or_else(|e| {
        eprintln!("[recent] cannot save: {e}");
        store.get()
    });
    let _ = app.emit(EVENT_RECENT_CHANGED, &recent);
    recent
}

fn copy_to_clipboard(app: &AppHandle, symbol: &str) -> Result<(), String> {
    app.clipboard()
        .write_text(symbol)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_recent(store: State<'_, RecentStore>) -> Vec<String> {
    store.get()
}

#[tauri::command]
pub fn copy_symbol(app: AppHandle, symbol: String) -> Result<SymbolResult, String> {
    if !recent::is_valid_symbol(&symbol) {
        return Err("invalid symbol".into());
    }
    copy_to_clipboard(&app, &symbol)?;
    Ok(SymbolResult {
        outcome: SymbolOutcome::Copied,
        recent: remember_recent(&app, &symbol),
    })
}

#[tauri::command]
pub async fn paste_symbol(app: AppHandle, symbol: String) -> Result<SymbolResult, String> {
    if !recent::is_valid_symbol(&symbol) {
        return Err("invalid symbol".into());
    }
    let worker_app = app.clone();
    let worker_symbol = symbol.clone();
    // Blocking work (waiting for focus, clipboard restore) off the main thread.
    let result = tauri::async_runtime::spawn_blocking(move || {
        let hide_app = worker_app.clone();
        text_replacer::paste_into_previous_app(&worker_symbol, move || {
            let inner = hide_app.clone();
            let _ = hide_app.run_on_main_thread(move || windows::hide_symbols(&inner));
        })
    })
    .await
    .map_err(|e| e.to_string())?;

    let outcome = match result {
        Ok(()) => SymbolOutcome::Pasted,
        Err(PasteError::NoPermission) => {
            copy_to_clipboard(&app, &symbol)?;
            SymbolOutcome::CopiedNeedsPermission
        }
        Err(PasteError::NoTarget) => {
            copy_to_clipboard(&app, &symbol)?;
            SymbolOutcome::CopiedNoTarget
        }
        Err(PasteError::Failed(e)) => return Err(e),
    };
    Ok(SymbolResult {
        outcome,
        recent: remember_recent(&app, &symbol),
    })
}

#[tauri::command]
pub fn open_accessibility_settings() {
    permissions::open_accessibility_settings();
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteAvailability {
    /// macOS Accessibility granted (always true on Windows).
    pub permission: bool,
    /// There is a remembered app to paste into.
    pub target: bool,
}

/// Lets the UI decide between "Pasted" and a copy fallback before acting.
#[tauri::command]
pub fn paste_available() -> PasteAvailability {
    PasteAvailability {
        permission: permissions::accessibility_trusted(),
        target: crate::active_app::has_target(),
    }
}
