//! Windows: clipboard text snapshot / restore and Ctrl+V via SendInput.
//!
//! Limitation: only Unicode text is saved and restored. Other clipboard
//! formats (images, files) are not kept across a paste. See docs/TESTING.md.

use ::windows::Win32::Foundation::{HANDLE, HGLOBAL};
use ::windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use ::windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_C, VK_CONTROL, VK_LWIN, VK_MENU,
    VK_RWIN, VK_SHIFT, VK_V,
};

const CF_UNICODETEXT: u32 = 13;

struct Opened;
impl Opened {
    fn open() -> Result<Self, String> {
        // Another app may hold the clipboard for a moment: retry briefly.
        for _ in 0..10 {
            // SAFETY: no owner window needed.
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Opened);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Err("cannot open the clipboard".into())
    }
}
impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: we opened it.
        let _ = unsafe { CloseClipboard() };
    }
}

fn read_text() -> Option<String> {
    let _guard = Opened::open().ok()?;
    // SAFETY: format check, then read and copy out while locked.
    unsafe {
        IsClipboardFormatAvailable(CF_UNICODETEXT).ok()?;
        let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
        let hglobal = HGLOBAL(handle.0);
        let ptr = GlobalLock(hglobal) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        let _ = GlobalUnlock(hglobal);
        Some(text)
    }
}

fn write_text(text: &str) -> Result<(), String> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let _guard = Opened::open()?;
    // SAFETY: allocate movable memory, copy, hand ownership to the clipboard.
    unsafe {
        EmptyClipboard().map_err(|e| e.to_string())?;
        let hglobal = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(|e| e.to_string())?;
        let ptr = GlobalLock(hglobal) as *mut u16;
        if ptr.is_null() {
            return Err("cannot lock clipboard memory".into());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hglobal);
        SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hglobal.0))).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub struct Clipboard {
    text: Option<String>,
}

impl Clipboard {
    pub fn save() -> Self {
        Self { text: read_text() }
    }

    pub fn set_text(text: &str) -> Result<isize, String> {
        write_text(text)?;
        // SAFETY: no preconditions.
        Ok(unsafe { GetClipboardSequenceNumber() } as isize)
    }

    pub fn change_count() -> isize {
        // SAFETY: no preconditions.
        unsafe { GetClipboardSequenceNumber() as isize }
    }

    pub fn read_text() -> Option<String> {
        read_text()
    }

    pub fn unchanged_since(marker: isize) -> bool {
        // SAFETY: no preconditions.
        unsafe { GetClipboardSequenceNumber() as isize == marker }
    }

    pub fn restore(self) {
        if let Some(text) = self.text {
            let _ = write_text(&text);
        }
    }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// True while Ctrl, Alt, Shift or Win is held.
pub fn modifiers_down() -> bool {
    [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
        .iter()
        // SAFETY: no preconditions.
        .any(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0)
}

pub fn send_paste_shortcut() -> Result<(), String> {
    send_ctrl(VK_V)
}

pub fn send_copy_shortcut() -> Result<(), String> {
    send_ctrl(VK_C)
}

fn send_ctrl(vk: VIRTUAL_KEY) -> Result<(), String> {
    let inputs = [
        key(VK_CONTROL, false),
        key(vk, false),
        key(vk, true),
        key(VK_CONTROL, true),
    ];
    // SAFETY: well-formed INPUT array.
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err("SendInput was blocked".into())
    }
}

fn marked(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                // Lets the listener recognise and skip our own events.
                dwExtraInfo: crate::input_listener::INJECTED_MARK as usize,
            },
        },
    }
}

/// Deletes `count` characters before the caret and types `text` instead.
pub fn replace_before_caret(count: usize, text: &str) -> Result<(), String> {
    let mut inputs = Vec::new();
    for _ in 0..count {
        inputs.push(marked(VK_BACK, 0, KEYBD_EVENT_FLAGS(0)));
        inputs.push(marked(VK_BACK, 0, KEYEVENTF_KEYUP));
    }
    // KEYEVENTF_UNICODE types the character whatever the layout is.
    for unit in text.encode_utf16() {
        inputs.push(marked(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE));
        inputs.push(marked(
            VIRTUAL_KEY(0),
            unit,
            KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
        ));
    }
    // SAFETY: well-formed INPUT array.
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err("SendInput was blocked".into())
    }
}
