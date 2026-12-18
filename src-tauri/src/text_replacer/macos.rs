//! macOS: NSPasteboard snapshot / restore and Cmd+V via CGEvent.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
};
use objc2_foundation::{NSArray, NSData, NSString};

/// kVK_ANSI_V: the physical V key. Cmd+V works by physical key on every layout.
const KEY_V: u16 = 9;

/// A full copy of every item and type on the general pasteboard
/// (text, rich text, images, files), held as plain bytes.
pub struct Clipboard {
    items: Vec<Vec<(String, Vec<u8>)>>,
}

impl Clipboard {
    pub fn save() -> Self {
        let pb = NSPasteboard::generalPasteboard();
        let mut items = Vec::new();
        if let Some(list) = pb.pasteboardItems() {
            for item in list.iter() {
                let mut entries = Vec::new();
                for ty in item.types().iter() {
                    if let Some(data) = item.dataForType(&ty) {
                        entries.push((ty.to_string(), data.to_vec()));
                    }
                }
                items.push(entries);
            }
        }
        Self { items }
    }

    /// Puts plain text on the clipboard. Returns the change count to compare later.
    pub fn set_text(text: &str) -> Result<isize, String> {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        // SAFETY: NSPasteboardTypeString is a constant provided by AppKit.
        let ok = pb.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
        if !ok {
            return Err("cannot write to the pasteboard".into());
        }
        Ok(pb.changeCount())
    }

    pub fn change_count() -> isize {
        NSPasteboard::generalPasteboard().changeCount()
    }

    pub fn read_text() -> Option<String> {
        let pb = NSPasteboard::generalPasteboard();
        // SAFETY: NSPasteboardTypeString is a constant provided by AppKit.
        pb.stringForType(unsafe { NSPasteboardTypeString })
            .map(|s| s.to_string())
    }

    pub fn unchanged_since(marker: isize) -> bool {
        NSPasteboard::generalPasteboard().changeCount() == marker
    }

    pub fn restore(self) {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        if self.items.is_empty() {
            return;
        }
        let objects: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = self
            .items
            .iter()
            .map(|entries| {
                let item = NSPasteboardItem::new();
                for (ty, bytes) in entries {
                    item.setData_forType(&NSData::with_bytes(bytes), &NSString::from_str(ty));
                }
                ProtocolObject::from_retained(item)
            })
            .collect();
        pb.writeObjects(&NSArray::from_retained_slice(&objects));
    }
}

/// kVK_ANSI_C
const KEY_C: u16 = 8;

fn post_key(source: Option<&CGEventSource>, key: u16, key_down: bool) -> Result<(), String> {
    let event =
        CGEvent::new_keyboard_event(source, key, key_down).ok_or("cannot create a key event")?;
    CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    Ok(())
}

fn send_cmd(key: u16) -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
    post_key(source.as_deref(), key, true)?;
    post_key(source.as_deref(), key, false)?;
    Ok(())
}

pub fn send_paste_shortcut() -> Result<(), String> {
    send_cmd(KEY_V)
}

pub fn send_copy_shortcut() -> Result<(), String> {
    send_cmd(KEY_C)
}

/// True while Cmd, Ctrl, Option or Shift is held.
pub fn modifiers_down() -> bool {
    CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState).intersects(
        CGEventFlags::MaskCommand
            | CGEventFlags::MaskControl
            | CGEventFlags::MaskAlternate
            | CGEventFlags::MaskShift,
    )
}

/// kVK_Delete: the Backspace key.
const KEY_BACKSPACE: u16 = 51;

/// Posts one key down + up, marked as ours so the listener skips it.
fn post_marked(
    source: Option<&CGEventSource>,
    key: u16,
    text: Option<&[u16]>,
) -> Result<(), String> {
    for down in [true, false] {
        let event =
            CGEvent::new_keyboard_event(source, key, down).ok_or("cannot create a key event")?;
        // No modifiers, even if the user still holds Shift.
        CGEvent::set_flags(Some(&event), CGEventFlags(0));
        CGEvent::set_integer_value_field(
            Some(&event),
            CGEventField::EventSourceUserData,
            crate::input_listener::INJECTED_MARK,
        );
        if let Some(units) = text {
            // SAFETY: pointer and length come from a live slice.
            unsafe {
                CGEvent::keyboard_set_unicode_string(Some(&event), units.len() as _, units.as_ptr())
            };
        }
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    }
    // Small pause: some apps (Electron, browsers) drop events posted too fast.
    std::thread::sleep(std::time::Duration::from_millis(3));
    Ok(())
}

/// Deletes `count` characters before the caret and types `text` instead.
pub fn replace_before_caret(count: usize, text: &str) -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
    for _ in 0..count {
        post_marked(source.as_deref(), KEY_BACKSPACE, None)?;
    }
    // One character per event: the layout does not matter for Unicode events.
    for ch in text.chars() {
        let mut buf = [0u16; 2];
        post_marked(source.as_deref(), 0, Some(ch.encode_utf16(&mut buf)))?;
    }
    Ok(())
}
