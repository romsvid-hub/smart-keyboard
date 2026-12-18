//! Typing into other apps on the user's behalf.
//!
//! Stage 3: pasting a symbol into the previously active field.
//!   1. remember the active app before the popover opens (active_app);
//!   2. save the clipboard and put the symbol on it;
//!   3. give focus back to the remembered app;
//!   4. send Cmd+V / Ctrl+V;
//!   5. restore the previous clipboard contents.
//!
//!
//! Stage 5: replacing the word just typed (Backspace x N, then the
//! corrected text as Unicode key events, marked so our listener skips them).

use std::time::Duration;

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
    if platform::Clipboard::unchanged_since(marker) {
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

/// Puts text on the clipboard (fallback when replacing is not safe).
pub fn copy_text(text: &str) -> Result<(), String> {
    platform::Clipboard::set_text(text).map(|_| ())
}
