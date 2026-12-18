//! What the user is typing into: the focused app and text element, the text
//! caret position and the selected text.
//!
//! macOS: Accessibility API (AXUIElement), needs the Accessibility permission.
//! Windows: UI Automation plus GetGUIThreadInfo for classic edit controls.
//!
//! Privacy: selected text is read only when the caller asks (after a
//! selection gesture or the fix hotkey) and is never logged or saved.
//! Nothing is read from password fields.

use crate::hint_window::Rect;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;

#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as platform;

/// Longest selection we look at. Longer ones are ignored.
pub const MAX_SELECTION_CHARS: usize = 2000;

/// The context of the next key press.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Focus {
    /// macOS bundle id or Windows process file name of the app in front.
    pub app_id: Option<String>,
    /// One of our own windows is in front.
    pub own_app: bool,
    /// A password field has focus, or the OS hides key input (Secure Input).
    pub secure: bool,
    /// A full-screen window is in front and no text field has focus
    /// (a game, a video player).
    pub fullscreen_no_text: bool,
}

/// Reads the current focus. Takes a few milliseconds; call off the main thread.
pub fn focus() -> Focus {
    #[cfg(any(target_os = "macos", windows))]
    return platform::focus();
    #[allow(unreachable_code)]
    Focus::default()
}

/// The text caret, in the units the input listener reports mouse positions
/// in (macOS: global points, Windows: physical pixels). None when the app
/// does not tell.
pub fn caret_rect() -> Option<Rect> {
    #[cfg(any(target_os = "macos", windows))]
    return platform::caret_rect().filter(plausible);
    #[allow(unreachable_code)]
    None
}

/// The selected text in the focused element.
///
/// * `None` - the app does not expose its selection (or it is a password field);
/// * `Some("")` - the app exposes it and nothing is selected.
pub fn selected_text() -> Option<String> {
    #[cfg(any(target_os = "macos", windows))]
    return platform::selected_text();
    #[allow(unreachable_code)]
    None
}

/// A selection worth looking at: not blank and not too long.
pub fn usable_selection(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= MAX_SELECTION_CHARS
}

/// Some apps report an empty or absurd rectangle instead of an error.
fn plausible(r: &Rect) -> bool {
    r.h > 2.0 && r.h < 400.0 && r.w >= 0.0 && r.w < 4000.0 && !(r.x == 0.0 && r.y == 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_limits() {
        assert!(usable_selection("ghbdsn"));
        assert!(!usable_selection("  \n "));
        assert!(!usable_selection(&"a".repeat(MAX_SELECTION_CHARS + 1)));
    }

    #[test]
    fn rejects_empty_and_huge_rects() {
        let ok = Rect {
            x: 100.0,
            y: 200.0,
            w: 1.0,
            h: 18.0,
        };
        assert!(plausible(&ok));
        assert!(!plausible(&Rect { h: 0.0, ..ok }));
        assert!(!plausible(&Rect { h: 900.0, ..ok }));
        assert!(!plausible(&Rect {
            x: 0.0,
            y: 0.0,
            ..ok
        }));
    }
}
