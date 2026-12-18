//! The small hint near the cursor ("ghbdsn → привіт").
//!
//! The window never takes focus (focusable = false), so typing goes on in
//! the app the user is in. Stage 5 places it near the mouse pointer; stage 6
//! moves it next to the text caret when the OS can tell where it is.

use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder,
};

use crate::typing::HintView;

pub const HINT: &str = "hint";
/// Offset from the pointer, logical pixels.
const OFFSET_X: f64 = 14.0;
const OFFSET_Y: f64 = 22.0;

/// Window rectangle in the units the input listener reports mouse clicks in:
/// macOS logical points, Windows physical pixels.
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, HINT, WebviewUrl::App("hint.html".into()))
        .title("Smart Keyboard")
        .inner_size(260.0, 44.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .focusable(false)
        .focused(false)
        .accept_first_mouse(true)
        .visible(false)
        .build()?;
    Ok(())
}

/// Shows the hint next to the mouse pointer. Call on the main thread.
pub fn show(app: &AppHandle, view: &HintView) -> Option<Rect> {
    let window = app.get_webview_window(HINT)?;
    let _ = app.emit_to(HINT, "hint", view);
    if let Ok(cursor) = app.cursor_position() {
        let scale = app
            .monitor_from_point(cursor.x, cursor.y)
            .ok()
            .flatten()
            .map(|m| m.scale_factor())
            .unwrap_or(1.0);
        let mut x = cursor.x + OFFSET_X * scale;
        let mut y = cursor.y + OFFSET_Y * scale;
        // Keep the hint on the screen the pointer is on.
        if let (Ok(Some(monitor)), Ok(size)) = (
            app.monitor_from_point(cursor.x, cursor.y),
            window.outer_size(),
        ) {
            let (mp, ms) = (monitor.position(), monitor.size());
            let right = (mp.x + ms.width as i32) as f64;
            let bottom = (mp.y + ms.height as i32) as f64;
            if x + size.width as f64 > right {
                x = right - size.width as f64 - 4.0;
            }
            if y + size.height as f64 > bottom {
                y = cursor.y - size.height as f64 - 8.0 * scale;
            }
        }
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
    let _ = window.show();
    rect(app)
}

pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(HINT) {
        let _ = window.hide();
    }
}

/// The page tells its size after layout so the window wraps the pill tightly
/// (empty transparent space must not catch clicks).
pub fn resize(app: &AppHandle, width: f64, height: f64) -> Option<Rect> {
    let window = app.get_webview_window(HINT)?;
    let _ = window.set_size(LogicalSize::new(
        width.clamp(40.0, 600.0),
        height.clamp(20.0, 120.0),
    ));
    rect(app)
}

fn rect(app: &AppHandle) -> Option<Rect> {
    let window = app.get_webview_window(HINT)?;
    let pos = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    let (x, y, w, h) = (
        pos.x as f64,
        pos.y as f64,
        size.width as f64,
        size.height as f64,
    );
    if cfg!(target_os = "macos") {
        let s = window.scale_factor().ok()?;
        Some(Rect {
            x: x / s,
            y: y / s,
            w: w / s,
            h: h / s,
        })
    } else {
        Some(Rect { x, y, w, h })
    }
}
