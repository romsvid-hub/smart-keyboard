//! Live typing: listener → engine → detector → hint, sound, correction.
//!
//! One thread reads raw events from the listener and owns the word buffer.
//! Nothing typed is logged or written to disk. A shown hint keeps the word
//! and its correction only until the hint goes away (at most a few seconds).

pub mod engine;

use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::hint_window::{self, Rect};
use crate::input_listener::{self, RawEvent, RawKey, Special};
use crate::layout::{self, KeyStroke, LayoutPair};
use crate::settings::{CorrectionMode, SettingsStore};
use crate::state::AppState;
use crate::text_replacer::{self, PasteError};
use crate::{active_app, detector, sound};
use engine::{Engine, Hint, Input};

/// The hint disappears after this long without a click.
const HINT_TIMEOUT: Duration = Duration::from_secs(4);
/// How long "Copied" / "Fixed" stays visible.
const RESULT_TIMEOUT: Duration = Duration::from_millis(1300);

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum HintState {
    /// Waiting for a click.
    Hint,
    /// Replaced automatically (auto mode) or after a click.
    Fixed,
    /// Copied to the clipboard instead.
    Copied,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HintView {
    pub id: u64,
    pub typed: String,
    pub corrected: String,
    pub state: HintState,
}

struct Pending {
    id: u64,
    hint: Hint,
    /// Something was typed or clicked after the hint: replacing is no longer safe.
    stale: bool,
    state: HintState,
}

#[derive(Default)]
pub struct TypingState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    pending: Option<Pending>,
    next_id: u64,
    rect: Option<Rect>,
}

impl TypingState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("typing state poisoned")
    }

    pub fn view(&self) -> Option<HintView> {
        self.lock().pending.as_ref().map(|p| HintView {
            id: p.id,
            typed: p.hint.typed.clone(),
            corrected: p.hint.corrected.clone(),
            state: p.state,
        })
    }

    pub fn set_rect(&self, rect: Option<Rect>) {
        self.lock().rect = rect;
    }
}

/// Starts listening. Call from `setup` (main thread: layouts are read there).
pub fn start(app: &AppHandle) {
    let Some(pair) = LayoutPair::from_layouts(layout::enabled_layouts()) else {
        eprintln!("[typing] no Ukrainian + English layout pair enabled: detection is off");
        return;
    };
    eprintln!("[typing] layouts: {} (uk), {} (en)", pair.uk.id, pair.en.id);
    let (tx, rx) = mpsc::channel();
    input_listener::start(tx);
    let app = app.clone();
    std::thread::Builder::new()
        .name("typing".into())
        .spawn(move || {
            detector::warm_up();
            run(app, pair, rx);
        })
        .expect("cannot start the typing thread");
}

fn run(app: AppHandle, pair: LayoutPair, rx: mpsc::Receiver<RawEvent>) {
    let mut engine = Engine::new(pair.clone());
    let mut processed: u64 = 0;
    for event in rx {
        processed += 1;
        if app.state::<AppState>().is_paused() {
            engine.feed(Input::Reset);
            dismiss(&app, None);
            continue;
        }
        match event {
            RawEvent::MouseDown { x, y } => {
                let state = app.state::<TypingState>();
                let on_hint = {
                    let inner = state.lock();
                    inner.pending.is_some() && inner.rect.is_some_and(|r| r.contains(x, y))
                };
                if !on_hint {
                    mark_stale(&app);
                    engine.feed(Input::Reset);
                }
            }
            RawEvent::Key(key) => {
                let had_hint = app.state::<TypingState>().lock().pending.is_some();
                mark_stale(&app);
                let (hint, boundary) = engine.feed_ex(to_input(&key, &pair));
                match hint {
                    Some(hint) => on_hint(&app, hint, processed),
                    // The hint stays while the next word is typed and goes
                    // away at that word's end.
                    None if boundary && had_hint => dismiss(&app, None),
                    None => {}
                }
            }
        }
    }
}

/// Turns a raw key into an engine input.
fn to_input(key: &RawKey, pair: &LayoutPair) -> Input {
    if key.modifier {
        return Input::Reset;
    }
    match key.special {
        Some(Special::Backspace) => return Input::Backspace,
        Some(Special::Break) => return Input::Break,
        Some(Special::Navigation) => return Input::Reset,
        None => {}
    }
    let stroke = KeyStroke {
        code: key.code,
        shift: key.shift,
    };
    let lang = key.layout_id.as_deref().and_then(|id| pair.lang_of(id));
    let ch = key.ch.or_else(|| {
        // Windows: no character from the hook, read it from the layout table.
        let c = pair.get(lang?).char_for(stroke)?;
        Some(if key.caps_lock && c.is_alphabetic() {
            flip_case(c)
        } else {
            c
        })
    });
    match ch {
        Some(ch) if !ch.is_control() => Input::Text { stroke, ch, lang },
        // Keys without a character (F-keys, numpad on Windows, ...): we cannot
        // tell what they did to the text, so start over.
        _ => Input::Reset,
    }
}

fn flip_case(c: char) -> char {
    if c.is_uppercase() {
        c.to_lowercase().next().unwrap_or(c)
    } else {
        c.to_uppercase().next().unwrap_or(c)
    }
}

fn mark_stale(app: &AppHandle) {
    if let Some(p) = app.state::<TypingState>().lock().pending.as_mut() {
        p.stale = true;
    }
}

fn on_hint(app: &AppHandle, hint: Hint, processed: u64) {
    let settings = app.state::<SettingsStore>().get();
    let auto = settings.correction_mode == CorrectionMode::Auto && hint.fixable;
    // The app the user types in: the place to return to after a click.
    active_app::remember();

    let typing = app.state::<TypingState>();
    let id = {
        let mut inner = typing.lock();
        inner.next_id += 1;
        let id = inner.next_id;
        inner.pending = Some(Pending {
            id,
            hint: hint.clone(),
            stale: false,
            state: HintState::Hint,
        });
        id
    };

    let mut state = HintState::Hint;
    if auto {
        // Replace only if no other key arrived after the boundary.
        state = if input_listener::event_count() == processed {
            match text_replacer::replace_before_caret(hint.erase, &hint.retype) {
                Ok(()) => HintState::Fixed,
                Err(_) => copy_fallback(&hint),
            }
        } else {
            copy_fallback(&hint)
        };
        set_state(app, id, state);
    }

    let view = HintView {
        id,
        typed: hint.typed,
        corrected: hint.corrected,
        state,
    };
    let (sound_on, volume) = (settings.sound_enabled, settings.sound_volume);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if sound_on {
            sound::play(volume);
        }
        let rect = hint_window::show(&handle, &view);
        handle.state::<TypingState>().set_rect(rect);
    });
    let timeout = if state == HintState::Hint {
        HINT_TIMEOUT
    } else {
        RESULT_TIMEOUT
    };
    dismiss_later(app, id, timeout);
}

fn copy_fallback(hint: &Hint) -> HintState {
    match text_replacer::copy_text(&hint.corrected) {
        Ok(()) => HintState::Copied,
        Err(_) => HintState::Hint,
    }
}

fn set_state(app: &AppHandle, id: u64, state: HintState) {
    if let Some(p) = app
        .state::<TypingState>()
        .lock()
        .pending
        .as_mut()
        .filter(|p| p.id == id)
    {
        p.state = state;
    }
}

/// Hides the hint. With `id`, only if that hint is still the current one.
pub fn dismiss(app: &AppHandle, id: Option<u64>) {
    let state = app.state::<TypingState>();
    {
        let mut inner = state.lock();
        match (&inner.pending, id) {
            (None, _) => return,
            (Some(p), Some(id)) if p.id != id => return,
            _ => {}
        }
        // Forget the word as soon as the hint is gone.
        inner.pending = None;
        inner.rect = None;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || hint_window::hide(&handle));
}

fn dismiss_later(app: &AppHandle, id: u64, after: Duration) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(after);
        dismiss(&app, Some(id));
    });
}

/// A click on the hint: replace the word if nothing was typed after it,
/// otherwise copy the correction. Blocking: call off the main thread.
pub fn apply(app: &AppHandle) -> Option<HintState> {
    let typing = app.state::<TypingState>();
    let (id, hint, stale, state) = {
        let inner = typing.lock();
        let p = inner.pending.as_ref()?;
        (p.id, p.hint.clone(), p.stale, p.state)
    };
    if state != HintState::Hint {
        return Some(state);
    }
    let result = if stale || !hint.fixable {
        copy_fallback(&hint)
    } else {
        // Hide first so the replacement goes to the app, not to us.
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || hint_window::hide(&handle));
        match text_replacer::replace_before_caret(hint.erase, &hint.retype) {
            Ok(()) => HintState::Fixed,
            Err(PasteError::NoPermission | PasteError::NoTarget | PasteError::Failed(_)) => {
                copy_fallback(&hint)
            }
        }
    };
    set_state(app, id, result);
    if result == HintState::Fixed {
        dismiss(app, Some(id));
    } else {
        let view = HintView {
            id,
            typed: hint.typed,
            corrected: hint.corrected,
            state: result,
        };
        let _ = app.emit_to(hint_window::HINT, "hint", &view);
        dismiss_later(app, id, RESULT_TIMEOUT);
    }
    Some(result)
}
