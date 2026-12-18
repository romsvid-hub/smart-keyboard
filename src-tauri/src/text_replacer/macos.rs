//! macOS: NSPasteboard snapshot / restore and Cmd+V via CGEvent.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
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

fn post_key(source: Option<&CGEventSource>, key_down: bool) -> Result<(), String> {
    let event =
        CGEvent::new_keyboard_event(source, KEY_V, key_down).ok_or("cannot create a key event")?;
    CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    Ok(())
}

pub fn send_paste_shortcut() -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
    post_key(source.as_deref(), true)?;
    post_key(source.as_deref(), false)?;
    Ok(())
}
