//! The global fix hotkey (docs/CONCEPT.md, 3.4).
//!
//! Registered through the global-shortcut plugin, so the key press goes to
//! us only. The handler runs `typing::hotkey` on its own thread because it
//! waits for the modifiers to be released and types into the app in front.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::settings::SettingsStore;
use crate::typing;

/// One fix at a time: a second press (or key repeat) while a fix types
/// would mix two replacements.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Registers the hotkey from the settings, replacing the previous one.
pub fn apply(app: &AppHandle) {
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    let Some(accelerator) = app.state::<SettingsStore>().get().fix_hotkey.accelerator() else {
        return;
    };
    let result = shortcuts.on_shortcut(accelerator, |app, _shortcut, event| {
        if event.state == ShortcutState::Pressed && !BUSY.swap(true, Ordering::SeqCst) {
            let app = app.clone();
            std::thread::spawn(move || {
                typing::hotkey(&app);
                BUSY.store(false, Ordering::SeqCst);
            });
        }
    });
    if let Err(e) = result {
        // Another app may own this combination already.
        eprintln!("[hotkey] cannot register {accelerator}: {e}");
    }
}
