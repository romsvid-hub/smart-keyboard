//! macOS: listen-only CGEventTap on its own CFRunLoop thread.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

use objc2_core_foundation::{kCFRunLoopCommonModes, CFMachPort, CFRunLoop};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventMask, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType, CGPreflightListenEventAccess,
    CGRequestListenEventAccess,
};

use super::{RawEvent, RawKey, Special, INJECTED_MARK};

/// The tap, so the callback can re-enable it after a timeout.
static TAP: AtomicPtr<CFMachPort> = AtomicPtr::new(std::ptr::null_mut());

pub fn has_permission() -> bool {
    CGPreflightListenEventAccess()
}

fn special(code: u16) -> Option<Special> {
    // Virtual keycodes from HIToolbox Events.h (kVK_*).
    match code {
        51 => Some(Special::Backspace),
        36 | 76 | 48 => Some(Special::Break), // Return, keypad Enter, Tab
        53 | 117 | 115 | 119 | 116 | 121 | 123..=126 => Some(Special::Navigation),
        _ => None,
    }
}

/// Arrows, Home, End, Page Up, Page Down (kVK_*).
fn moves_caret(code: u16) -> bool {
    matches!(code, 115 | 116 | 119 | 121 | 123..=126)
}

/// kVK_ANSI_A
const KEY_A: u16 = 0;

fn mask(t: CGEventType) -> CGEventMask {
    1 << t.0
}

unsafe extern "C-unwind" fn callback(
    _proxy: CGEventTapProxy,
    ty: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: user_info is the leaked Sender from `run`; event is valid for the call.
    let tx = unsafe { &*(user_info as *const Sender<RawEvent>) };
    let ev = unsafe { event.as_ref() };

    if ty == CGEventType::TapDisabledByTimeout || ty == CGEventType::TapDisabledByUserInput {
        let tap = TAP.load(Ordering::SeqCst);
        if !tap.is_null() {
            // SAFETY: the tap lives for the whole process.
            CGEvent::tap_enable(unsafe { &*tap }, true);
        }
        return event.as_ptr();
    }

    if ty == CGEventType::KeyDown {
        if CGEvent::integer_value_field(Some(ev), CGEventField::EventSourceUserData)
            == INJECTED_MARK
        {
            return event.as_ptr();
        }
        let code =
            CGEvent::integer_value_field(Some(ev), CGEventField::KeyboardEventKeycode) as u16;
        let flags = CGEvent::flags(Some(ev));
        let shift = flags.contains(CGEventFlags::MaskShift);
        let command = flags.contains(CGEventFlags::MaskCommand);
        let mut buf = [0u16; 4];
        let mut len = 0;
        // SAFETY: valid buffer and length pointer.
        unsafe {
            CGEvent::keyboard_get_unicode_string(
                Some(ev),
                buf.len() as _,
                &mut len,
                buf.as_mut_ptr(),
            )
        };
        let ch = (len == 1).then(|| char::from_u32(buf[0] as u32)).flatten();
        super::send(
            tx,
            RawEvent::Key(RawKey {
                code,
                shift,
                caps_lock: flags.contains(CGEventFlags::MaskAlphaShift),
                modifier: flags.intersects(
                    CGEventFlags::MaskCommand
                        | CGEventFlags::MaskControl
                        | CGEventFlags::MaskAlternate,
                ),
                ctrl: flags.contains(CGEventFlags::MaskControl),
                alt: flags.contains(CGEventFlags::MaskAlternate),
                special: special(code),
                ch,
                layout_id: None,
                selects: (shift && moves_caret(code)) || (command && code == KEY_A),
            }),
        );
    } else {
        let p = CGEvent::location(Some(ev));
        let event = if ty == CGEventType::LeftMouseUp {
            RawEvent::MouseUp { x: p.x, y: p.y }
        } else {
            RawEvent::MouseDown { x: p.x, y: p.y }
        };
        super::send(tx, event);
    }
    // Listen-only tap: the return value is ignored, the event passes unchanged.
    event.as_ptr()
}

fn run(tx: Sender<RawEvent>) {
    if !has_permission() {
        // Shows the system prompt once; the user grants it in System Settings.
        CGRequestListenEventAccess();
    }
    let user_info = Box::into_raw(Box::new(tx)) as *mut c_void;
    let events = mask(CGEventType::KeyDown)
        | mask(CGEventType::LeftMouseDown)
        | mask(CGEventType::LeftMouseUp)
        | mask(CGEventType::RightMouseDown)
        | mask(CGEventType::OtherMouseDown);
    let mut warned = false;
    let tap = loop {
        // SAFETY: callback matches CGEventTapCallBack; user_info lives forever.
        let tap = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::TailAppendEventTap,
                CGEventTapOptions::ListenOnly,
                events,
                Some(callback),
                user_info,
            )
        };
        match tap {
            Some(tap) => break tap,
            // No permission yet: try again until the user grants it.
            None => {
                if !warned {
                    eprintln!(
                        "[input] waiting for the Input Monitoring permission \
                         (System Settings > Privacy & Security > Input Monitoring). \
                         In development it belongs to the app that ran `npm run tauri dev`."
                    );
                    warned = true;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    };
    TAP.store(
        objc2_core_foundation::CFRetained::as_ptr(&tap).as_ptr(),
        Ordering::SeqCst,
    );
    let Some(source) = CFMachPort::new_run_loop_source(None, Some(&tap), 0) else {
        eprintln!("[input] cannot create a run loop source");
        return;
    };
    let Some(run_loop) = CFRunLoop::current() else {
        return;
    };
    // SAFETY: kCFRunLoopCommonModes is a constant provided by CoreFoundation.
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    CGEvent::tap_enable(&tap, true);
    super::set_listening(true);
    eprintln!("[input] listening for key presses (listen-only)");
    CFRunLoop::run();
    super::set_listening(false);
    // Keep the tap alive while the run loop runs.
    drop(tap);
}

pub fn start(tx: Sender<RawEvent>) {
    std::thread::Builder::new()
        .name("input-listener".into())
        .spawn(move || run(tx))
        .expect("cannot start the input listener thread");
}
