//! Windows: low-level keyboard and mouse hooks on their own thread.
//!
//! The hook procedures only copy a few numbers and always call
//! CallNextHookEx: no event is ever blocked or changed. ToUnicodeEx is not
//! called here (it would change the keyboard state and break dead keys).

use std::sync::mpsc::Sender;
use std::sync::OnceLock;

use ::windows::core::PCWSTR;
use ::windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN,
    VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
    SetWindowsHookExW, TranslateMessage, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
    MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
    WM_RBUTTONDOWN, WM_SYSKEYDOWN,
};

use super::{RawEvent, RawKey, Special, INJECTED_MARK};
use crate::layout;

static TX: OnceLock<Sender<RawEvent>> = OnceLock::new();

fn pressed(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: no preconditions.
    let state = unsafe { GetAsyncKeyState(vk.0 as i32) };
    state < 0
}

fn special(vk: VIRTUAL_KEY) -> Option<Special> {
    match vk {
        VK_BACK => Some(Special::Backspace),
        VK_RETURN | VK_TAB => Some(Special::Break),
        VK_ESCAPE | VK_DELETE | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END
        | VK_PRIOR | VK_NEXT => Some(Special::Navigation),
        _ => None,
    }
}

fn foreground_layout() -> Option<String> {
    // SAFETY: no preconditions.
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let hkl = ::windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout(thread);
        (!hkl.0.is_null()).then(|| layout::win_layout_id(hkl))
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && (wparam.0 == WM_KEYDOWN as usize || wparam.0 == WM_SYSKEYDOWN as usize)
    {
        // SAFETY: for WH_KEYBOARD_LL, lparam points to a KBDLLHOOKSTRUCT.
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let ours = kb.flags.contains(LLKHF_INJECTED) && kb.dwExtraInfo == INJECTED_MARK as usize;
        if let (false, Some(tx)) = (ours, TX.get()) {
            let vk = VIRTUAL_KEY(kb.vkCode as u16);
            super::send(
                tx,
                RawEvent::Key(RawKey {
                    code: kb.scanCode as u16,
                    shift: pressed(VK_SHIFT),
                    // SAFETY: no preconditions. The low bit is the toggle state.
                    caps_lock: unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0,
                    modifier: pressed(VK_CONTROL)
                        || pressed(VK_MENU)
                        || pressed(VK_LWIN)
                        || pressed(VK_RWIN),
                    special: special(vk),
                    // Space has no entry in the layout tables.
                    ch: (vk == VK_SPACE).then_some(' '),
                    layout_id: foreground_layout(),
                }),
            );
        }
    }
    // SAFETY: always pass the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let msg = wparam.0 as u32;
    if code == HC_ACTION as i32 && matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        // SAFETY: for WH_MOUSE_LL, lparam points to an MSLLHOOKSTRUCT.
        let m = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if let Some(tx) = TX.get() {
            super::send(
                tx,
                RawEvent::MouseDown {
                    x: m.pt.x as f64,
                    y: m.pt.y as f64,
                },
            );
        }
    }
    // SAFETY: always pass the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

pub fn start(tx: Sender<RawEvent>) {
    if TX.set(tx).is_err() {
        return;
    }
    std::thread::Builder::new()
        .name("input-listener".into())
        .spawn(|| unsafe {
            let module = GetModuleHandleW(PCWSTR::null()).ok();
            let kb = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard_proc),
                module.map(Into::into),
                0,
            );
            let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module.map(Into::into), 0);
            if kb.is_err() || mouse.is_err() {
                eprintln!("[input] cannot install keyboard hooks");
                return;
            }
            super::set_listening(true);
            eprintln!("[input] listening for key presses (listen-only)");
            // Low-level hooks are called through this thread's message loop.
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            super::set_listening(false);
        })
        .expect("cannot start the input listener thread");
}
