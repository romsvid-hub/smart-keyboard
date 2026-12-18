//! Runtime state that is not persisted.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct AppState {
    /// Detection paused from the tray menu. Not saved: a restart resumes.
    paused: AtomicBool,
    /// When the symbols popover was last hidden because it lost focus.
    /// Used to ignore the tray click that caused that focus loss.
    symbols_hidden_at: Mutex<Option<Instant>>,
}

impl AppState {
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }

    pub fn mark_symbols_hidden(&self) {
        *self.symbols_hidden_at.lock().expect("state lock poisoned") = Some(Instant::now());
    }

    pub fn symbols_hidden_recently(&self, within: Duration) -> bool {
        self.symbols_hidden_at
            .lock()
            .expect("state lock poisoned")
            .is_some_and(|t| t.elapsed() < within)
    }
}
