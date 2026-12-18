//! macOS: layout tables from Text Input Sources (TIS) and UCKeyTranslate.
//!
//! All TIS calls must run on the main thread.

use std::ffi::{c_char, c_void, CStr};

use super::{KeyLayout, KeyStroke, Lang};

type CFTypeRef = *const c_void;
type CFArrayRef = *const c_void;
type CFStringRef = *const c_void;
type CFDataRef = *const c_void;
type TISInputSourceRef = *const c_void;

const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const UC_KEY_ACTION_DOWN: u16 = 0;
const UC_KEY_TRANSLATE_NO_DEAD_KEYS: u32 = 1; // 1 << kUCKeyTranslateNoDeadKeysBit
/// (shiftKey >> 8) & 0xFF, as UCKeyTranslate expects.
const SHIFT_STATE: u32 = (1 << 9) >> 8;
/// Virtual keycodes of the main character block (ANSI + ISO section key).
const KEYCODES: std::ops::RangeInclusive<u16> = 0..=50;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFArrayGetCount(array: CFArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CFArrayRef, index: isize) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFStringGetCString(s: CFStringRef, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFDataGetBytePtr(data: CFDataRef) -> *const u8;
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    static kTISPropertyInputSourceID: CFStringRef;
    static kTISPropertyInputSourceLanguages: CFStringRef;
    static kTISPropertyUnicodeKeyLayoutData: CFStringRef;
    static kTISPropertyInputSourceType: CFStringRef;
    static kTISTypeKeyboardLayout: CFStringRef;

    fn TISCreateInputSourceList(properties: CFTypeRef, include_all_installed: u8) -> CFArrayRef;
    fn TISGetInputSourceProperty(source: TISInputSourceRef, key: CFStringRef) -> CFTypeRef;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> TISInputSourceRef;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const c_void,
        virtual_key_code: u16,
        key_action: u16,
        modifier_key_state: u32,
        keyboard_type: u32,
        key_translate_options: u32,
        dead_key_state: *mut u32,
        max_string_length: usize,
        actual_string_length: *mut usize,
        unicode_string: *mut u16,
    ) -> i32;
}

/// Reads a CFString into a Rust String.
unsafe fn cf_string(s: CFStringRef) -> Option<String> {
    if s.is_null() || CFGetTypeID(s) != CFStringGetTypeID() {
        return None;
    }
    let mut buf = [0 as c_char; 256];
    if CFStringGetCString(
        s,
        buf.as_mut_ptr(),
        buf.len() as isize,
        CF_STRING_ENCODING_UTF8,
    ) == 0
    {
        return None;
    }
    Some(CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
}

unsafe fn source_id(source: TISInputSourceRef) -> Option<String> {
    cf_string(TISGetInputSourceProperty(source, kTISPropertyInputSourceID))
}

/// First language of the input source ("uk", "en", ...).
unsafe fn source_lang(source: TISInputSourceRef) -> Option<Lang> {
    let langs = TISGetInputSourceProperty(source, kTISPropertyInputSourceLanguages);
    if langs.is_null() || CFGetTypeID(langs) != CFArrayGetTypeID() || CFArrayGetCount(langs) == 0 {
        return None;
    }
    match cf_string(CFArrayGetValueAtIndex(langs, 0))?.as_str() {
        "uk" => Some(Lang::Uk),
        "en" => Some(Lang::En),
        _ => None,
    }
}

unsafe fn is_keyboard_layout(source: TISInputSourceRef) -> bool {
    let ty = cf_string(TISGetInputSourceProperty(
        source,
        kTISPropertyInputSourceType,
    ));
    ty.is_some() && ty == cf_string(kTISTypeKeyboardLayout)
}

/// Builds the key table of one layout with UCKeyTranslate.
unsafe fn build_table(source: TISInputSourceRef, id: String, lang: Lang) -> Option<KeyLayout> {
    let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
    if data.is_null() {
        return None;
    }
    let layout = CFDataGetBytePtr(data) as *const c_void;
    let kbd_type = LMGetKbdType() as u32;
    let mut entries = Vec::new();
    for code in KEYCODES {
        for shift in [false, true] {
            let mut dead_state = 0u32;
            let mut len = 0usize;
            let mut chars = [0u16; 4];
            let status = UCKeyTranslate(
                layout,
                code,
                UC_KEY_ACTION_DOWN,
                if shift { SHIFT_STATE } else { 0 },
                kbd_type,
                UC_KEY_TRANSLATE_NO_DEAD_KEYS,
                &mut dead_state,
                chars.len(),
                &mut len,
                chars.as_mut_ptr(),
            );
            if status != 0 || len != 1 {
                continue;
            }
            if let Some(ch) = char::from_u32(chars[0] as u32) {
                entries.push((KeyStroke { code, shift }, ch));
            }
        }
    }
    let table = KeyLayout::new(id, lang, entries);
    (!table.is_empty()).then_some(table)
}

pub fn enabled_layouts() -> Vec<KeyLayout> {
    let mut out = Vec::new();
    // SAFETY: CF/TIS calls with objects owned by the list, released at the end.
    unsafe {
        let list = TISCreateInputSourceList(std::ptr::null(), 0);
        if list.is_null() {
            return out;
        }
        for i in 0..CFArrayGetCount(list) {
            let source = CFArrayGetValueAtIndex(list, i);
            if !is_keyboard_layout(source) {
                continue;
            }
            let (Some(id), Some(lang)) = (source_id(source), source_lang(source)) else {
                continue;
            };
            if let Some(table) = build_table(source, id, lang) {
                out.push(table);
            }
        }
        CFRelease(list);
    }
    out
}

pub fn current_layout_id() -> Option<String> {
    // SAFETY: the copied source is released after reading its id.
    unsafe {
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return None;
        }
        let id = source_id(source);
        CFRelease(source);
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the real layouts of this Mac. Prints what it finds; checks the
    /// classic examples when both Ukrainian and English layouts are enabled.
    #[test]
    fn os_layouts() {
        let layouts = enabled_layouts();
        for l in &layouts {
            eprintln!("layout {} {:?} keys={}", l.id, l.lang, l.len());
        }
        eprintln!("current: {:?}", current_layout_id());
        if let Some(pair) = super::super::LayoutPair::from_layouts(layouts) {
            assert_eq!(pair.convert("ghbdsn", Lang::En).as_deref(), Some("привіт"));
            assert_eq!(pair.convert("руддщ", Lang::Uk).as_deref(), Some("hello"));
            // End to end with the detector on this Mac's real layouts.
            let alt = pair.convert("ghbdsn", Lang::En);
            assert!(matches!(
                crate::detector::check("ghbdsn", Lang::En, alt.as_deref()),
                crate::detector::Verdict::Wrong { ref corrected, .. } if corrected == "привіт"
            ));
        }
    }
}
