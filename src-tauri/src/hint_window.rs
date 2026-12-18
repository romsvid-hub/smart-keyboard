//! The small hint near the cursor ("ghbdsn → привіт").
//!
//! The window never takes focus (focusable = false), so typing goes on in
//! the app the user is in. It sits under the text caret when the OS tells
//! where the caret is (accessibility module), otherwise near the mouse.

use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, PhysicalPosition,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::typing::HintView;

pub const HINT: &str = "hint";
/// Gap between the caret and the hint, logical pixels.
const CARET_GAP: f64 = 6.0;
/// Transparent padding around the pill inside the window (see hint page).
const PILL_INSET: f64 = 8.0;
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

/// Top-left corner for a window of `size` under `caret`, flipped above it
/// near the bottom of `screen` and kept inside the screen horizontally.
/// All values in the same units.
pub fn place(caret: Rect, size: (f64, f64), screen: Rect, gap: f64, inset: f64) -> (f64, f64) {
    let (w, h) = size;
    let mut y = caret.y + caret.h + gap - inset;
    if y + h > screen.y + screen.h {
        y = caret.y - h - gap + inset;
    }
    let right = screen.x + screen.w - w;
    let x = (caret.x - inset).min(right).max(screen.x);
    (x, y.max(screen.y))
}

/// macOS works in points (logical), Windows in physical pixels: the units of
/// the input listener and the accessibility module.
fn units_per_pixel(scale: f64) -> f64 {
    if cfg!(target_os = "macos") {
        scale
    } else {
        1.0
    }
}

fn monitor_rect(m: &Monitor) -> Rect {
    let u = units_per_pixel(m.scale_factor());
    Rect {
        x: m.position().x as f64 / u,
        y: m.position().y as f64 / u,
        w: m.size().width as f64 / u,
        h: m.size().height as f64 / u,
    }
}

/// Moves the window under the caret. False if no monitor holds the caret.
fn place_at_caret(app: &AppHandle, window: &WebviewWindow, caret: Rect) -> bool {
    let Ok(monitors) = app.available_monitors() else {
        return false;
    };
    let Some(monitor) = monitors
        .iter()
        .find(|m| monitor_rect(m).contains(caret.x, caret.y))
    else {
        return false;
    };
    let Ok(size) = window.outer_size() else {
        return false;
    };
    let scale = monitor.scale_factor();
    let u = units_per_pixel(scale);
    // Spacing is in logical pixels; on Windows the units are physical.
    let px = scale / u;
    let (x, y) = place(
        caret,
        (size.width as f64 / u, size.height as f64 / u),
        monitor_rect(monitor),
        CARET_GAP * px,
        PILL_INSET * px,
    );
    if cfg!(target_os = "macos") {
        window.set_position(LogicalPosition::new(x, y)).is_ok()
    } else {
        window.set_position(PhysicalPosition::new(x, y)).is_ok()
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

/// Shows the hint under the text caret, or next to the mouse pointer when
/// the caret position is unknown. Call on the main thread.
pub fn show(app: &AppHandle, view: &HintView, caret: Option<Rect>) -> Option<Rect> {
    let window = app.get_webview_window(HINT)?;
    let _ = app.emit_to(HINT, "hint", view);
    let at_caret = caret.is_some_and(|c| place_at_caret(app, &window, c));
    if at_caret {
        // Positioned.
    } else if let Ok(cursor) = app.cursor_position() {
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

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1440.0,
        h: 900.0,
    };

    fn caret(x: f64, y: f64) -> Rect {
        Rect {
            x,
            y,
            w: 1.0,
            h: 18.0,
        }
    }

    #[test]
    fn goes_under_the_caret() {
        let (x, y) = place(caret(300.0, 200.0), (200.0, 44.0), SCREEN, 6.0, 8.0);
        assert_eq!((x, y), (292.0, 216.0));
    }

    #[test]
    fn flips_above_near_the_bottom() {
        let (_, y) = place(caret(300.0, 880.0), (200.0, 44.0), SCREEN, 6.0, 8.0);
        assert!(
            y + 44.0 <= 880.0 + 8.0,
            "hint must end above the caret line"
        );
    }

    #[test]
    fn stays_inside_horizontally() {
        let (x, _) = place(caret(1430.0, 200.0), (200.0, 44.0), SCREEN, 6.0, 8.0);
        assert_eq!(x, 1240.0);
        let (x, _) = place(caret(2.0, 200.0), (200.0, 44.0), SCREEN, 6.0, 8.0);
        assert_eq!(x, 0.0);
    }

    #[test]
    fn works_on_a_second_screen_left_of_the_main_one() {
        let left = Rect {
            x: -1920.0,
            y: 0.0,
            w: 1920.0,
            h: 1080.0,
        };
        let (x, y) = place(caret(-1000.0, 500.0), (200.0, 44.0), left, 6.0, 8.0);
        assert_eq!((x, y), (-1008.0, 516.0));
    }
}
