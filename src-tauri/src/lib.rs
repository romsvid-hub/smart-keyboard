//! Smart Keyboard application entry point.
//!
//! A background app that lives in the menu bar (macOS) / tray (Windows).
//! Stage 2: tray, menu, pause, settings, autostart, single instance.
//! Stage 3: symbols popover with copy / paste and recent symbols.
//! Stage 4: layout tables and the detector.
//! Stage 5: live typing (input_listener → typing → hint_window, sound).
//! Stage 6: caret position, exclusions, selection fix and its hotkey.
//! Stage 7: first-run introduction (onboarding window).

mod accessibility;
mod active_app;
mod autostart;
mod commands;
pub mod detector;
mod exclusions;
mod hint_window;
mod hotkey;
mod input_listener;
mod labels;
pub mod layout;
mod permissions;
mod recent;
mod selection;
mod settings;
mod sound;
mod state;
mod text_replacer;
mod tray;
mod typing;
mod windows;

use tauri::{Manager, RunEvent};
use tauri_plugin_autostart::MacosLauncher;

pub fn run() {
    let app = tauri::Builder::default()
        // Must be registered first: a second launch only opens the symbols
        // window of the instance that is already running.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            windows::show_symbols(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_positioner::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::get_paused,
            commands::set_paused,
            commands::open_settings,
            commands::hide_symbols,
            commands::get_recent,
            commands::copy_symbol,
            commands::paste_symbol,
            commands::open_accessibility_settings,
            commands::paste_available,
            commands::get_hint,
            commands::hint_apply,
            commands::hint_dismiss,
            commands::hint_resize,
            commands::detection_status,
            commands::open_input_monitoring_settings,
            commands::finish_onboarding,
            commands::set_try_field,
            commands::request_accessibility,
            commands::restart_app,
        ])
        .setup(|app| {
            // No Dock icon: the app lives in the menu bar.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let store = settings::SettingsStore::load(app.handle())?;
            app.manage(store);
            app.manage(state::AppState::default());
            app.manage(recent::RecentStore::load(app.handle())?);
            app.manage(typing::TypingState::default());
            active_app::init();

            autostart::sync(app.handle());
            tray::create(app.handle())?;
            windows::setup_symbols_window(app.handle());
            windows::refresh_titles(app.handle());
            hint_window::create(app.handle())?;
            typing::start(app.handle());
            hotkey::apply(app.handle());
            if !app
                .state::<settings::SettingsStore>()
                .get()
                .onboarding_completed
            {
                windows::show_onboarding(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Smart Keyboard");

    app.run(handle_run_event);
}

// `app` is only used on macOS (Reopen).
fn handle_run_event(#[allow(unused_variables)] app: &tauri::AppHandle, event: RunEvent) {
    match event {
        // Closing the last window must not quit a tray app. Only an
        // explicit exit (Quit in the menu) passes a code and goes through.
        RunEvent::ExitRequested { api, code, .. } if code.is_none() => {
            api.prevent_exit();
        }
        // macOS: launching the app again from Applications / Launchpad
        // while it runs sends Reopen instead of starting a second process.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => windows::show_symbols(app),
        _ => {}
    }
}
