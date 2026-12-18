//! Commands the UI can call through `invoke`.

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::autostart;
use crate::hotkey;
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
    if old.fix_hotkey != saved.fix_hotkey {
        hotkey::apply(&app);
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

// --- Live typing hint ---------------------------------------------------

#[tauri::command]
pub fn get_hint(state: State<'_, crate::typing::TypingState>) -> Option<crate::typing::HintView> {
    state.view()
}

/// Click on the hint: fix the word, or copy the correction.
#[tauri::command]
pub async fn hint_apply(app: AppHandle) -> Result<Option<crate::typing::HintState>, String> {
    tauri::async_runtime::spawn_blocking(move || crate::typing::apply(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn hint_dismiss(app: AppHandle) {
    crate::typing::dismiss(&app, None);
}

/// The hint page reports its content size so the window wraps it.
#[tauri::command]
pub fn hint_resize(app: AppHandle, width: f64, height: f64) {
    let rect = crate::hint_window::resize(&app, width, height);
    app.state::<crate::typing::TypingState>().set_rect(rect);
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectionStatus {
    /// macOS Input Monitoring granted (always true on Windows).
    pub input_permission: bool,
    /// The listener receives events.
    pub listening: bool,
    /// macOS Accessibility granted (needed to fix words in place).
    pub accessibility: bool,
}

#[tauri::command]
pub fn detection_status() -> DetectionStatus {
    DetectionStatus {
        input_permission: crate::input_listener::has_permission(),
        listening: crate::input_listener::is_listening(),
        accessibility: crate::permissions::accessibility_trusted(),
    }
}

// --- Onboarding (stage 7) ----------------------------------------------

/// Saves that the introduction was seen, once.
pub fn mark_onboarded(app: &AppHandle) {
    let store = app.state::<SettingsStore>();
    let mut settings = store.get();
    if settings.onboarding_completed {
        return;
    }
    settings.onboarding_completed = true;
    match store.update(settings) {
        Ok(saved) => {
            let _ = app.emit(EVENT_SETTINGS_CHANGED, &saved);
        }
        Err(e) => eprintln!("[onboarding] cannot save: {e}"),
    }
}

/// "Start" or "Skip": closes the introduction and opens the symbols window.
#[tauri::command]
pub fn finish_onboarding(app: AppHandle) {
    mark_onboarded(&app);
    app.state::<AppState>().set_try_field(false);
    if let Some(window) = app.get_webview_window(windows::ONBOARDING) {
        let _ = window.close();
    }
    windows::show_symbols(&app);
}

/// The "try it" field got or lost focus.
#[tauri::command]
pub fn set_try_field(state: State<'_, AppState>, active: bool) {
    state.set_try_field(active);
}

/// macOS: the system dialog for Accessibility. Returns whether it is granted.
#[tauri::command]
pub fn request_accessibility() -> bool {
    permissions::request_accessibility()
}

/// macOS can need a restart before Input Monitoring takes effect.
#[tauri::command]
pub fn restart_app(app: AppHandle) {
    app.restart();
}

#[tauri::command]
pub fn open_input_monitoring_settings() {
    crate::input_listener::open_permission_settings();
}
