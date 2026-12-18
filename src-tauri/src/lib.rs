//! Smart Keyboard application entry point.
//!
//! A background app that lives in the menu bar (macOS) / tray (Windows).
//! Stage 2: tray, menu, pause, settings, autostart, single instance.
//! Detection modules (input_listener, layout, detector, ...) come later.

mod autostart;
mod commands;
mod labels;
mod settings;
mod state;
mod tray;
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
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_positioner::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::get_paused,
            commands::set_paused,
            commands::open_settings,
            commands::hide_symbols,
        ])
        .setup(|app| {
            // No Dock icon: the app lives in the menu bar.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let store = settings::SettingsStore::load(app.handle())?;
            app.manage(store);
            app.manage(state::AppState::default());

            autostart::sync(app.handle());
            tray::create(app.handle())?;
            windows::setup_symbols_window(app.handle());
            windows::refresh_titles(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Smart Keyboard");

    app.run(|app, event| match event {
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
    });
}
