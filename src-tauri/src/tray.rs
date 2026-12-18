//! Menu bar (macOS) / system tray (Windows) icon and its menu.
//!
//! Left click: symbols popover. Right click: Settings, Pause / Resume, Quit.

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::labels;
use crate::settings::SettingsStore;
use crate::state::AppState;
use crate::windows;

const TRAY_ID: &str = "main";
const MENU_SETTINGS: &str = "settings";
const MENU_INTRO: &str = "intro";
const MENU_PAUSE: &str = "pause";
const MENU_QUIT: &str = "quit";

/// Event broadcast to all windows when pause changes. Payload: bool.
pub const EVENT_PAUSED_CHANGED: &str = "paused-changed";

/// Menu items kept around so their text can change later.
struct TrayMenu {
    settings: MenuItem<Wry>,
    intro: MenuItem<Wry>,
    pause: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

fn icon(paused: bool) -> tauri::Result<Image<'static>> {
    // macOS: monochrome template image, recolored by the system for
    // light/dark menu bars. Windows: a small colored icon.
    #[cfg(target_os = "macos")]
    let bytes: &[u8] = if paused {
        include_bytes!("../icons/tray/template-paused.png")
    } else {
        include_bytes!("../icons/tray/template.png")
    };
    #[cfg(not(target_os = "macos"))]
    let bytes: &[u8] = if paused {
        include_bytes!("../icons/tray/color-paused.png")
    } else {
        include_bytes!("../icons/tray/color.png")
    };
    Image::from_bytes(bytes)
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let lang = app.state::<SettingsStore>().get().language;
    let l = labels::for_language(lang);

    let settings = MenuItem::with_id(app, MENU_SETTINGS, l.settings, true, None::<&str>)?;
    let intro = MenuItem::with_id(app, MENU_INTRO, l.intro, true, None::<&str>)?;
    let pause = MenuItem::with_id(app, MENU_PAUSE, l.pause, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, l.quit, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &settings,
            &intro,
            &pause,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    TrayIconBuilder::with_id(TRAY_ID)
        // Template on macOS, plain icon elsewhere.
        .icon_templated(icon(false)?)
        .tooltip(l.tooltip_active)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_SETTINGS => windows::show_settings(app),
            MENU_INTRO => windows::show_onboarding(app),
            MENU_PAUSE => {
                let paused = !app.state::<AppState>().is_paused();
                set_paused(app, paused);
            }
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // Lets the positioner plugin know where the icon is.
            tauri_plugin_positioner::on_tray_event(tray.app_handle(), &event);
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                windows::toggle_symbols(tray.app_handle());
            }
        })
        .build(app)?;

    app.manage(TrayMenu {
        settings,
        intro,
        pause,
        quit,
    });
    Ok(())
}

pub fn set_paused(app: &AppHandle, paused: bool) {
    app.state::<AppState>().set_paused(paused);
    refresh(app);
    let _ = app.emit(EVENT_PAUSED_CHANGED, paused);
}

/// Updates menu texts, tooltip and icon from the current language and pause state.
pub fn refresh(app: &AppHandle) {
    let lang = app.state::<SettingsStore>().get().language;
    let paused = app.state::<AppState>().is_paused();
    let l = labels::for_language(lang);

    if let Some(menu) = app.try_state::<TrayMenu>() {
        let _ = menu.settings.set_text(l.settings);
        let _ = menu.intro.set_text(l.intro);
        let _ = menu.pause.set_text(if paused { l.resume } else { l.pause });
        let _ = menu.quit.set_text(l.quit);
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(if paused {
            l.tooltip_paused
        } else {
            l.tooltip_active
        }));
        if let Ok(image) = icon(paused) {
            // Template on macOS, plain icon elsewhere.
            let _ = tray.set_icon_templated(Some(image));
        }
    }
}
