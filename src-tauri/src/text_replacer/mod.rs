//! Typing into other apps on the user's behalf.
//!
//! * Pasting a symbol into the previously active field: save the clipboard,
//!   put the symbol on it, give focus back to the remembered app, send
//!   Cmd+V / Ctrl+V, then restore the previous clipboard contents.
//! * Replacing the word just typed: Backspace x N, then the corrected text
//!   as Unicode key events, marked so our own listener skips them.
//! * Replacing a selection: typed, or pasted when it is long or has line
//!   breaks. Reading a selection falls back to Cmd+C / Ctrl+C.

use std::time::{Duration, Instant};

use crate::active_app;
use crate::permissions;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;

#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as platform;

/// How long the target app has to come to the front.
const ACTIVATE_TIMEOUT: Duration = Duration::from_millis(800);
/// How long the target app gets to read the clipboard before we restore it.
const PASTE_SETTLE: Duration = Duration::from_millis(400);

#[derive(Debug, PartialEq, Eq)]
pub enum PasteError {
    /// macOS Accessibility permission is missing.
    NoPermission,
    /// No app to paste into, or it could not be activated.
    NoTarget,
    Failed(String),
}

/// Pastes `text` into the remembered app. Blocking: call off the main thread.
/// `hide_popover` runs once the clipboard is ready, right before focus moves.
pub fn paste_into_previous_app(text: &str, hide_popover: impl FnOnce()) -> Result<(), PasteError> {
    if !permissions::accessibility_trusted() {
        return Err(PasteError::NoPermission);
    }
    if !active_app::has_target() {
        return Err(PasteError::NoTarget);
    }

    let saved = platform::Clipboard::save();
    let marker = platform::Clipboard::set_text(text).map_err(PasteError::Failed)?;

    // Activate the target while our window is still in front (the OS allows
    // the hand-over), then hide the popover.
    let activated = active_app::restore(ACTIVATE_TIMEOUT);
    hide_popover();
    if !activated {
        // Leave the symbol on the clipboard so the user can paste manually.
        return Err(PasteError::NoTarget);
    }

    platform::send_paste_shortcut().map_err(PasteError::Failed)?;

    std::thread::sleep(PASTE_SETTLE);
    // Restore only if nobody changed the clipboard in the meantime.
    if platform::Clipboard::change_count() == marker {
        saved.restore();
    }
    Ok(())
}

/// How long to wait after focus comes back before typing.
const FOCUS_SETTLE: Duration = Duration::from_millis(60);

/// Deletes `erase` characters before the caret in the remembered app and
/// types `text`. Blocking: call off the main thread.
pub fn replace_before_caret(erase: usize, text: &str) -> Result<(), PasteError> {
    if !permissions::accessibility_trusted() {
        return Err(PasteError::NoPermission);
    }
    // A click on the hint may have brought our app forward (macOS).
    if !active_app::target_is_frontmost() {
        if !active_app::restore(ACTIVATE_TIMEOUT) {
            return Err(PasteError::NoTarget);
        }
        std::thread::sleep(FOCUS_SETTLE);
    }
    platform::replace_before_caret(erase, text).map_err(PasteError::Failed)
}

/// Waits until the user lets go of the hotkey modifiers, so our synthetic
/// keys are not read as shortcuts (Ctrl+Alt+letter).
pub fn wait_modifiers_released(timeout: Duration) -> bool {
    let start = Instant::now();
    while platform::modifiers_down() {
        if start.elapsed() > timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    true
}

/// How long the app gets to answer Cmd+C / Ctrl+C.
const COPY_TIMEOUT: Duration = Duration::from_millis(400);
/// After giving up, how long we still watch for a late copy to undo it.
const COPY_GRACE: Duration = Duration::from_millis(800);

/// Reads the selection of the app in front through the clipboard
/// (Cmd+C / Ctrl+C) and puts the previous clipboard back. Fallback for apps
/// that do not expose the selection through accessibility.
pub fn copy_selection() -> Option<String> {
    if !permissions::accessibility_trusted() {
        return None;
    }
    let saved = platform::Clipboard::save();
    let before = platform::Clipboard::change_count();
    platform::send_copy_shortcut().ok()?;
    let start = Instant::now();
    while platform::Clipboard::change_count() == before {
        if start.elapsed() > COPY_TIMEOUT + COPY_GRACE {
            // Nothing selected: the app left the clipboard alone.
            return None;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    if start.elapsed() > COPY_TIMEOUT {
        // A late copy: too slow to trust, but the clipboard must come back.
        saved.restore();
        return None;
    }
    let text = platform::Clipboard::read_text();
    saved.restore();
    text
}

/// Longer replacements are pasted instead of typed key by key.
const TYPE_LIMIT: usize = 200;

/// Replaces the selection in the remembered app with `text`. Typing over a
/// selection replaces it in every app. Blocking: call off the main thread.
pub fn replace_selection(text: &str) -> Result<(), PasteError> {
    // A typed line break is a Return press: chat apps would send the message.
    let multiline = text.contains(['\n', '\r', '\t']);
    if multiline || text.chars().count() > TYPE_LIMIT {
        paste_into_previous_app(text, || {})
    } else {
        replace_before_caret(0, text)
    }
}

/// Puts text on the clipboard (fallback when replacing is not safe).
pub fn copy_text(text: &str) -> Result<(), String> {
    platform::Clipboard::set_text(text).map(|_| ())
}
