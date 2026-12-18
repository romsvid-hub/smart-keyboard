//! Live typing: listener → engine → detector → hint, sound, correction.
//! Also the selection fix: a hint after text in the wrong layout is
//! selected, and the fix hotkey.
//!
//! One thread reads raw events from the listener and owns the word buffer.
//! Nothing typed or selected is logged or written to disk. A shown hint
//! keeps its text only until the hint goes away (a few seconds).

pub mod engine;

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::hint_window::{self, Rect};
use crate::input_listener::{self, RawEvent, RawKey, Special};
use crate::layout::{self, KeyStroke, LayoutPair};
use crate::settings::{CorrectionMode, Settings, SettingsStore};
use crate::state::AppState;
use crate::text_replacer::{self, PasteError};
use crate::{accessibility, active_app, detector, exclusions, selection, sound};
use engine::{Engine, Hint, Input};

/// The hint disappears after this long without a click.
const HINT_TIMEOUT: Duration = Duration::from_secs(4);
/// The selection hint waits a little longer: the user is reading.
const SELECTION_HINT_TIMEOUT: Duration = Duration::from_secs(6);
/// How long "Copied" / "Fixed" stays visible.
const RESULT_TIMEOUT: Duration = Duration::from_millis(1300);
/// Focus and exclusions are read again after this long, or sooner after a
/// click, Enter, Tab or a shortcut.
const CONTEXT_TTL: Duration = Duration::from_millis(1500);
/// Wait after the last selection gesture before reading the selection.
const SELECTION_DELAY: Duration = Duration::from_millis(250);
/// Longest selected text shown in the hint.
const PREVIEW_CHARS: usize = 40;
/// How long the user may hold the hotkey modifiers before we give up.
const MODIFIER_WAIT: Duration = Duration::from_millis(1500);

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The word just typed.
    Word,
    /// Selected text.
    Selection,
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
    kind: Kind,
    hint: Hint,
    /// Something was typed or clicked after the hint: replacing is no longer safe.
    stale: bool,
    state: HintState,
}

impl Pending {
    fn view(&self) -> HintView {
        let (typed, corrected) = match self.kind {
            Kind::Word => (self.hint.typed.clone(), self.hint.corrected.clone()),
            Kind::Selection => (
                selection::preview(&self.hint.typed, PREVIEW_CHARS),
                selection::preview(&self.hint.corrected, PREVIEW_CHARS),
            ),
        };
        HintView {
            id: self.id,
            typed,
            corrected,
            state: self.state,
        }
    }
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
    /// The layouts found at start, for the hotkey.
    pair: Option<LayoutPair>,
}

impl TypingState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("typing state poisoned")
    }

    pub fn view(&self) -> Option<HintView> {
        self.lock().pending.as_ref().map(Pending::view)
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
    app.state::<TypingState>().lock().pair = Some(pair.clone());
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

fn settings(app: &AppHandle) -> Settings {
    app.state::<SettingsStore>().get()
}

fn paused(app: &AppHandle) -> bool {
    app.state::<AppState>().is_paused()
}

/// Whether detection may run in the focused app, cached for CONTEXT_TTL.
#[derive(Default)]
struct Context {
    allowed: bool,
    checked: Option<Instant>,
    reason: Option<exclusions::Reason>,
}

impl Context {
    fn invalidate(&mut self) {
        self.checked = None;
    }

    fn allowed(&mut self, app: &AppHandle) -> bool {
        if self.checked.is_some_and(|t| t.elapsed() < CONTEXT_TTL) {
            return self.allowed;
        }
        let reason = exclusions::check(&accessibility::focus(), &settings(app));
        if reason != self.reason {
            match reason {
                Some(r) => eprintln!("[typing] quiet here: {r:?}"),
                None => eprintln!("[typing] active"),
            }
        }
        self.reason = reason;
        self.allowed = reason.is_none();
        self.checked = Some(Instant::now());
        self.allowed
    }
}

fn on_hint_rect(app: &AppHandle, x: f64, y: f64) -> bool {
    let typing = app.state::<TypingState>();
    let inner = typing.lock();
    inner.pending.is_some() && inner.rect.is_some_and(|r| r.contains(x, y))
}

fn pending_kind(app: &AppHandle) -> Option<Kind> {
    app.state::<TypingState>()
        .lock()
        .pending
        .as_ref()
        .map(|p| p.kind)
}

fn run(app: AppHandle, pair: LayoutPair, rx: mpsc::Receiver<RawEvent>) {
    let mut engine = Engine::new(pair.clone());
    let mut processed: u64 = 0;
    let mut context = Context::default();
    // When to read the selection, after the last selection gesture.
    let mut selection_due: Option<Instant> = None;
    loop {
        let event = match selection_due {
            Some(due) => match rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) => {
                    selection_due = None;
                    check_selection(&app, &pair);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(event) => event,
                Err(_) => return,
            },
        };
        processed += 1;
        if paused(&app) {
            engine.feed(Input::Reset);
            dismiss(&app, None);
            selection_due = None;
            continue;
        }
        match event {
            RawEvent::MouseDown { x, y } => {
                if !on_hint_rect(&app, x, y) {
                    mark_stale(&app);
                    if pending_kind(&app) == Some(Kind::Selection) {
                        dismiss(&app, None);
                    }
                    engine.feed(Input::Reset);
                    context.invalidate();
                    selection_due = None;
                }
            }
            RawEvent::MouseUp { x, y } => {
                if !on_hint_rect(&app, x, y) && settings(&app).selection_fix {
                    selection_due = Some(Instant::now() + SELECTION_DELAY);
                }
            }
            // The fix hotkey (Ctrl+Option+K / Ctrl+Alt+K or Ctrl+Shift+K) is
            // handled by `hotkey`; it must not make the hint stale.
            RawEvent::Key(key) if key.ctrl && key.code == input_listener::KEY_K => {}
            RawEvent::Key(key) => {
                selection_due = (key.selects && settings(&app).selection_fix)
                    .then(|| Instant::now() + SELECTION_DELAY);
                let kind = pending_kind(&app);
                mark_stale(&app);
                if kind == Some(Kind::Selection) {
                    // The selection is gone or changed: the hint is out of date.
                    dismiss(&app, None);
                }
                if key.modifier || key.special == Some(Special::Break) {
                    // Cmd+Tab, Alt+Tab, Tab, Enter: focus may move.
                    context.invalidate();
                }
                if !context.allowed(&app) {
                    engine.feed(Input::Reset);
                    continue;
                }
                let (hint, boundary) = engine.feed_ex(to_input(&key, &pair));
                match hint {
                    Some(hint) => on_word(&app, hint, processed),
                    // The hint stays while the next word is typed and goes
                    // away at that word's end.
                    None if boundary && kind == Some(Kind::Word) => dismiss(&app, None),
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

/// Stores a new hint and returns its id.
fn new_pending(app: &AppHandle, kind: Kind, hint: Hint, state: HintState) -> u64 {
    let typing = app.state::<TypingState>();
    let mut inner = typing.lock();
    inner.next_id += 1;
    let id = inner.next_id;
    inner.pending = Some(Pending {
        id,
        kind,
        hint,
        stale: false,
        state,
    });
    id
}

/// Shows the current hint near the caret, optionally with the sound.
fn present(app: &AppHandle, id: u64, sound_volume: Option<u8>, caret: Option<Rect>) {
    let Some(view) = app.state::<TypingState>().view().filter(|v| v.id == id) else {
        return;
    };
    let timeout = match (view.state, pending_kind(app)) {
        (HintState::Hint, Some(Kind::Selection)) => SELECTION_HINT_TIMEOUT,
        (HintState::Hint, _) => HINT_TIMEOUT,
        _ => RESULT_TIMEOUT,
    };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(volume) = sound_volume {
            sound::play(volume);
        }
        let rect = hint_window::show(&handle, &view, caret);
        handle.state::<TypingState>().set_rect(rect);
    });
    dismiss_later(app, id, timeout);
}

/// A word typed in the wrong layout.
fn on_word(app: &AppHandle, hint: Hint, processed: u64) {
    let settings = settings(app);
    let auto = settings.correction_mode == CorrectionMode::Auto && hint.fixable;
    // The app the user types in: the place to return to after a click.
    active_app::remember();
    let caret = accessibility::caret_rect();
    let id = new_pending(app, Kind::Word, hint.clone(), HintState::Hint);

    if auto {
        // Replace only if no other key arrived after the boundary.
        let state = if input_listener::event_count() == processed {
            match text_replacer::replace_before_caret(hint.erase, &hint.retype) {
                Ok(()) => HintState::Fixed,
                Err(_) => copy_fallback(&hint.corrected),
            }
        } else {
            copy_fallback(&hint.corrected)
        };
        set_state(app, id, state);
    }
    let sound = settings.sound_enabled.then_some(settings.sound_volume);
    present(app, id, sound, caret);
}

/// After a selection gesture: offer a fix if the selected text looks typed
/// in the wrong layout.
fn check_selection(app: &AppHandle, pair: &LayoutPair) {
    let settings = settings(app);
    if paused(app) || !settings.selection_fix {
        return;
    }
    if exclusions::check(&accessibility::focus(), &settings).is_some() {
        return;
    }
    let Some(text) = accessibility::selected_text() else {
        return;
    };
    if !accessibility::usable_selection(&text) {
        return;
    }
    let Some(corrected) = selection::fix(&text, pair, false) else {
        return;
    };
    active_app::remember();
    let caret = accessibility::caret_rect();
    let hint = selection_hint(text, corrected);
    let id = new_pending(app, Kind::Selection, hint, HintState::Hint);
    // No sound: the user is looking at the text already.
    present(app, id, None, caret);
}

fn selection_hint(text: String, corrected: String) -> Hint {
    Hint {
        typed: text,
        retype: corrected.clone(),
        corrected,
        erase: 0,
        fixable: true,
    }
}

/// The fix hotkey. With a hint on screen it acts like a click on it;
/// otherwise it fixes the selected text right away. Blocking: run it on its
/// own thread.
pub fn hotkey(app: &AppHandle) {
    if paused(app) {
        return;
    }
    let waiting = app
        .state::<TypingState>()
        .lock()
        .pending
        .as_ref()
        .is_some_and(|p| p.state == HintState::Hint);
    if waiting {
        apply(app);
        return;
    }
    let Some(pair) = app.state::<TypingState>().lock().pair.clone() else {
        return;
    };
    let settings = settings(app);
    if exclusions::check(&accessibility::focus(), &settings).is_some() {
        return;
    }
    // Our keys must not mix with the Ctrl/Alt the user still holds.
    if !text_replacer::wait_modifiers_released(MODIFIER_WAIT) {
        return;
    }
    active_app::remember();
    let text = match accessibility::selected_text() {
        Some(text) => text,
        // The app does not tell: ask it to copy the selection.
        None => match text_replacer::copy_selection() {
            Some(text) => text,
            None => return,
        },
    };
    if !accessibility::usable_selection(&text) {
        return;
    }
    let Some(corrected) = selection::fix(&text, &pair, true) else {
        return;
    };
    let caret = accessibility::caret_rect();
    let state = match text_replacer::replace_selection(&corrected) {
        Ok(()) => HintState::Fixed,
        Err(_) => copy_fallback(&corrected),
    };
    let id = new_pending(app, Kind::Selection, selection_hint(text, corrected), state);
    present(app, id, None, caret);
}

fn copy_fallback(text: &str) -> HintState {
    match text_replacer::copy_text(text) {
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
        // Forget the text as soon as the hint is gone.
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

/// A click on the hint: replace the text if nothing happened after the hint,
/// otherwise copy the correction. Blocking: call off the main thread.
pub fn apply(app: &AppHandle) -> Option<HintState> {
    let typing = app.state::<TypingState>();
    let (id, kind, hint, stale, state) = {
        let inner = typing.lock();
        let p = inner.pending.as_ref()?;
        (p.id, p.kind, p.hint.clone(), p.stale, p.state)
    };
    if state != HintState::Hint {
        return Some(state);
    }
    let result = if stale || !hint.fixable {
        copy_fallback(&hint.corrected)
    } else {
        // Hide first so the replacement goes to the app, not to us.
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || hint_window::hide(&handle));
        let done = match kind {
            Kind::Word => text_replacer::replace_before_caret(hint.erase, &hint.retype),
            Kind::Selection => text_replacer::replace_selection(&hint.corrected),
        };
        match done {
            Ok(()) => HintState::Fixed,
            Err(PasteError::NoPermission | PasteError::NoTarget | PasteError::Failed(_)) => {
                copy_fallback(&hint.corrected)
            }
        }
    };
    set_state(app, id, result);
    if result == HintState::Fixed {
        dismiss(app, Some(id));
    } else if let Some(view) = typing.view().filter(|v| v.id == id) {
        let _ = app.emit_to(hint_window::HINT, "hint", &view);
        dismiss_later(app, id, RESULT_TIMEOUT);
    }
    Some(result)
}
