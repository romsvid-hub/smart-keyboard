//! App windows: the symbols popover and the settings window.

use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_positioner::{Position, WindowExt};

use crate::active_app;
use crate::labels;
use crate::settings::SettingsStore;
use crate::state::AppState;

pub const SYMBOLS: &str = "symbols";
pub const SETTINGS: &str = "settings";
pub const ONBOARDING: &str = "onboarding";

/// Event sent to the symbols window each time it is shown.
pub const EVENT_SYMBOLS_SHOWN: &str = "symbols-shown";

/// Ignore a tray click that arrives this soon after the popover was hidden
/// by losing focus: that click is what took the focus away.
const REOPEN_DEBOUNCE: Duration = Duration::from_millis(300);

/// Wires up the symbols window declared in tauri.conf.json.
pub fn setup_symbols_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(SYMBOLS) else {
        return;
    };
    let handle = app.clone();
    window.on_window_event(move |event| match event {
        // Behave like a popover: hide when the user clicks elsewhere.
        WindowEvent::Focused(false) => hide_symbols(&handle),
        // Closing hides it; the window is reused.
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide_symbols(&handle);
        }
        _ => {}
    });
}

pub fn hide_symbols(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SYMBOLS) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
            app.state::<AppState>().mark_symbols_hidden();
        }
    }
}

/// Left click on the tray icon.
pub fn toggle_symbols(app: &AppHandle) {
    let Some(window) = app.get_webview_window(SYMBOLS) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        hide_symbols(app);
    } else if !app
        .state::<AppState>()
        .symbols_hidden_recently(REOPEN_DEBOUNCE)
    {
        show_symbols(app);
    }
}

/// Shows the popover under the tray icon, or centered on screen when the
/// tray position is unknown (e.g. opened by launching the app again).
pub fn show_symbols(app: &AppHandle) {
    let Some(window) = app.get_webview_window(SYMBOLS) else {
        return;
    };
    // Remember where the user was typing, for "paste into the active field".
    active_app::remember();
    if window
        .move_window_constrained(Position::TrayCenter)
        .is_err()
    {
        let _ = window.move_window(Position::Center);
    }
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit(EVENT_SYMBOLS_SHOWN, ());
}

pub fn show_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let lang = app.state::<SettingsStore>().get().language;
    let result = WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::App("settings.html".into()))
        .title(labels::for_language(lang).settings_title)
        .inner_size(620.0, 500.0)
        .min_inner_size(520.0, 420.0)
        .center()
        .focused(true)
        .build();
    match result {
        Ok(window) => {
            let _ = window.set_focus();
        }
        Err(e) => eprintln!("[windows] cannot open settings: {e}"),
    }
}

/// The first-run introduction (docs/CONCEPT.md, 7). Also opened from the
/// tray menu later.
pub fn show_onboarding(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(ONBOARDING) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let lang = app.state::<SettingsStore>().get().language;
    let result =
        WebviewWindowBuilder::new(app, ONBOARDING, WebviewUrl::App("onboarding.html".into()))
            .title(labels::for_language(lang).onboarding_title)
            .inner_size(560.0, 560.0)
            .resizable(false)
            .maximizable(false)
            .center()
            .focused(true)
            .build();
    match result {
        Ok(window) => {
            let handle = app.clone();
            window.on_window_event(move |event| match event {
                // The user closed the window: it counts as "skip". Quitting
                // or restarting the app does not, so a restart for the Input
                // Monitoring permission brings the introduction back.
                WindowEvent::CloseRequested { .. } => crate::commands::mark_onboarded(&handle),
                WindowEvent::Destroyed => handle.state::<AppState>().set_try_field(false),
                _ => {}
            });
            let _ = window.set_focus();
        }
        Err(e) => eprintln!("[windows] cannot open onboarding: {e}"),
    }
}

/// Re-applies localized window titles after a language change.
pub fn refresh_titles(app: &AppHandle) {
    let lang = app.state::<SettingsStore>().get().language;
    let l = labels::for_language(lang);
    if let Some(w) = app.get_webview_window(SETTINGS) {
        let _ = w.set_title(l.settings_title);
    }
    if let Some(w) = app.get_webview_window(SYMBOLS) {
        let _ = w.set_title(l.symbols_title);
    }
    if let Some(w) = app.get_webview_window(ONBOARDING) {
        let _ = w.set_title(l.onboarding_title);
    }
}
