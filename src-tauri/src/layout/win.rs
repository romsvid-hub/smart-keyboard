//! Windows: layout tables from ToUnicodeEx, built once ahead of time.
//!
//! ToUnicodeEx must never run inside the low-level keyboard hook: it
//! changes the kernel keyboard state and breaks dead keys. We call it here,
//! at startup or when layouts change, with flag 0x4 (do not change state,
//! Windows 10 1607+).

use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardLayoutList, MapVirtualKeyExW, ToUnicodeEx, HKL, MAPVK_VSC_TO_VK,
    VK_SHIFT,
};
use ::windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::{KeyLayout, KeyStroke, Lang};

/// Scan codes of the main character block: 0x02 ("1") .. 0x35 ("/"), plus 0x56 (ISO key).
fn scan_codes() -> impl Iterator<Item = u16> {
    (0x02u16..=0x35).chain(std::iter::once(0x56))
}

const TO_UNICODE_NO_STATE_CHANGE: u32 = 0x4;
const LANG_UKRAINIAN: u16 = 0x22;
const LANG_ENGLISH: u16 = 0x09;

fn lang_of(hkl: HKL) -> Option<Lang> {
    let lang_id = (hkl.0 as usize & 0xFFFF) as u16;
    match lang_id & 0x3FF {
        LANG_UKRAINIAN => Some(Lang::Uk),
        LANG_ENGLISH => Some(Lang::En),
        _ => None,
    }
}

/// Layout id as used in KeyLayout::id.
pub fn hkl_id(hkl: HKL) -> String {
    format!("{:016x}", hkl.0 as usize)
}

fn build_table(hkl: HKL, lang: Lang) -> KeyLayout {
    let mut entries = Vec::new();
    for sc in scan_codes() {
        // SAFETY: plain lookups with a valid HKL.
        let vk = unsafe { MapVirtualKeyExW(sc as u32, MAPVK_VSC_TO_VK, Some(hkl)) };
        if vk == 0 {
            continue;
        }
        for shift in [false, true] {
            let mut state = [0u8; 256];
            if shift {
                state[VK_SHIFT.0 as usize] = 0x80;
            }
            let mut buf = [0u16; 4];
            // SAFETY: valid buffers; flag 0x4 keeps the keyboard state intact.
            let n = unsafe {
                ToUnicodeEx(
                    vk,
                    sc as u32,
                    &state,
                    &mut buf,
                    TO_UNICODE_NO_STATE_CHANGE,
                    Some(hkl),
                )
            };
            if n == 1 {
                if let Some(ch) = char::from_u32(buf[0] as u32) {
                    entries.push((KeyStroke { code: sc, shift }, ch));
                }
            }
        }
    }
    KeyLayout::new(hkl_id(hkl), lang, entries)
}

pub fn enabled_layouts() -> Vec<KeyLayout> {
    // SAFETY: first call asks for the count, second fills the buffer.
    let count = unsafe { GetKeyboardLayoutList(None) };
    if count <= 0 {
        return Vec::new();
    }
    let mut list = vec![HKL::default(); count as usize];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut list)) } as usize;
    list.truncate(n);
    list.into_iter()
        .filter_map(|hkl| lang_of(hkl).map(|lang| build_table(hkl, lang)))
        .filter(|t| !t.is_empty())
        .collect()
}

/// Layout of the thread that owns the foreground window (the app being typed in).
pub fn current_layout_id() -> Option<String> {
    // SAFETY: no preconditions.
    unsafe {
        let hwnd = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(hwnd, None);
        let hkl = GetKeyboardLayout(thread);
        (!hkl.0.is_null()).then(|| hkl_id(hkl))
    }
}
