//! Global keyboard listener. Listen-only: it never blocks, delays or changes
//! an event, it only reads key codes and passes them on.
//!
//! macOS: a listen-only CGEventTap (needs the Input Monitoring permission).
//! Windows: WH_KEYBOARD_LL / WH_MOUSE_LL hooks that always call the next hook.
//!
//! Privacy: events go straight to the typing engine through a channel. They
//! are not logged or stored here.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod win;

/// Marks key events that Smart Keyboard posts itself (word replacement), so
/// the listener can skip them. macOS: kCGEventSourceUserData; Windows: dwExtraInfo.
pub const INJECTED_MARK: i64 = 0x534B_4B42; // "SKKB"

/// The K key: macOS kVK_ANSI_K, Windows scan code.
#[cfg(not(windows))]
pub const KEY_K: u16 = 40;
#[cfg(windows)]
pub const KEY_K: u16 = 0x25;

/// Keys that matter for word boundaries but produce no character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special {
    Backspace,
    /// Enter, keypad Enter, Tab.
    Break,
    /// Arrows, Home/End, Page Up/Down, Escape, Forward Delete.
    Navigation,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawKey {
    /// macOS virtual keycode / Windows scan code (see layout module).
    pub code: u16,
    pub shift: bool,
    pub caps_lock: bool,
    /// Cmd, Ctrl, Option/Alt or Win held: a shortcut, not text.
    pub modifier: bool,
    /// Control held (both fix hotkeys use Ctrl+K).
    pub ctrl: bool,
    /// Option (macOS) / Alt (Windows) held.
    pub alt: bool,
    pub special: Option<Special>,
    /// Character the OS produced (macOS). None on Windows: derived from the
    /// layout tables instead, because ToUnicodeEx must not run in the hook.
    pub ch: Option<char>,
    /// Active layout id (Windows HKL). None on macOS.
    pub layout_id: Option<String>,
    /// A key that usually changes the selection: Shift with arrows,
    /// Home/End, Page Up/Down, or Cmd+A / Ctrl+A.
    pub selects: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RawEvent {
    Key(RawKey),
    /// Any mouse button pressed. macOS: global points, top-left origin.
    /// Windows: physical pixels.
    MouseDown {
        x: f64,
        y: f64,
    },
    /// Left button released: a drag or a double click may have selected text.
    MouseUp {
        x: f64,
        y: f64,
    },
}

static LISTENING: AtomicBool = AtomicBool::new(false);
/// Number of events sent so far. The typing thread compares it with the
/// number it has handled to know that nothing newer is waiting.
static SENT: AtomicU64 = AtomicU64::new(0);

pub fn event_count() -> u64 {
    SENT.load(Ordering::SeqCst)
}

/// Sends an event to the typing thread. Called from the hook callbacks.
fn send(tx: &Sender<RawEvent>, event: RawEvent) {
    SENT.fetch_add(1, Ordering::SeqCst);
    let _ = tx.send(event);
}

/// True once the OS delivers key events to us.
pub fn is_listening() -> bool {
    LISTENING.load(Ordering::SeqCst)
}

fn set_listening(on: bool) {
    LISTENING.store(on, Ordering::SeqCst);
}

/// Starts the listener on its own thread. On macOS it waits, retrying,
/// until Input Monitoring is granted.
pub fn start(tx: Sender<RawEvent>) {
    #[cfg(target_os = "macos")]
    macos::start(tx);
    #[cfg(windows)]
    win::start(tx);
    #[cfg(not(any(target_os = "macos", windows)))]
    drop(tx);
}

/// macOS Input Monitoring permission. Always true elsewhere.
pub fn has_permission() -> bool {
    #[cfg(target_os = "macos")]
    return macos::has_permission();
    #[allow(unreachable_code)]
    true
}

/// Opens System Settings at Privacy & Security > Input Monitoring.
pub fn open_permission_settings() {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
        .spawn();
}
