//! macOS: Accessibility API (HIServices) through plain C calls.
//!
//! Every AX call goes to another process and can hang if that app is busy,
//! so a short global messaging timeout is set on the system-wide element.

use std::ffi::c_void;

use objc2_app_kit::NSWorkspace;

use super::Focus;
use crate::hint_window::Rect;

type CFTypeRef = *const c_void;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CFRange {
    location: isize,
    length: isize,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

// AXValueType (AXValue.h).
const AX_POINT: u32 = 1;
const AX_SIZE: u32 = 2;
const AX_RECT: u32 = 3;
const AX_RANGE: u32 = 4;
/// kCFStringEncodingUTF8
const UTF8: u32 = 0x0800_0100;
/// Seconds an app may take to answer one AX request.
const AX_TIMEOUT: f32 = 0.25;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateSystemWide() -> CFTypeRef;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementSetAttributeValue(
        element: CFTypeRef,
        attribute: CFTypeRef,
        value: CFTypeRef,
    ) -> i32;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, timeout: f32) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        attribute: CFTypeRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(
        element: CFTypeRef,
        attribute: CFTypeRef,
        parameter: CFTypeRef,
        result: *mut CFTypeRef,
    ) -> i32;
    fn AXValueCreate(value_type: u32, value: *const c_void) -> CFTypeRef;
    fn AXValueGetValue(value: CFTypeRef, value_type: u32, out: *mut c_void) -> u8;
    fn AXValueGetTypeID() -> usize;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(boolean: CFTypeRef) -> u8;
    fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        len: isize,
        encoding: u32,
        external: u8,
    ) -> CFTypeRef;
    fn CFStringGetLength(s: CFTypeRef) -> isize;
    fn CFStringGetCharacters(s: CFTypeRef, range: CFRange, buffer: *mut u16);
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(display: u32) -> CGRect;
}

/// An owned CoreFoundation object, released on drop.
struct Cf(CFTypeRef);

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: we own one reference (Create/Copy rule).
        unsafe { CFRelease(self.0) }
    }
}

impl Cf {
    fn new(ptr: CFTypeRef) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }

    fn string(s: &str) -> Option<Self> {
        // SAFETY: pointer and length come from a live &str.
        Self::new(unsafe {
            CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as isize, UTF8, 0)
        })
    }

    fn type_is(&self, id: usize) -> bool {
        // SAFETY: valid CF object.
        unsafe { CFGetTypeID(self.0) == id }
    }

    fn to_string(&self) -> Option<String> {
        // SAFETY: type checked before reading.
        unsafe {
            if !self.type_is(CFStringGetTypeID()) {
                return None;
            }
            let len = CFStringGetLength(self.0);
            let mut buf = vec![0u16; len.max(0) as usize];
            CFStringGetCharacters(
                self.0,
                CFRange {
                    location: 0,
                    length: len,
                },
                buf.as_mut_ptr(),
            );
            Some(String::from_utf16_lossy(&buf))
        }
    }

    fn to_bool(&self) -> Option<bool> {
        // SAFETY: type checked before reading.
        unsafe {
            self.type_is(CFBooleanGetTypeID())
                .then(|| CFBooleanGetValue(self.0) != 0)
        }
    }

    fn ax_value<T: Default>(&self, value_type: u32) -> Option<T> {
        let mut out = T::default();
        // SAFETY: type checked; `out` matches `value_type` at every call site.
        let ok = unsafe {
            self.type_is(AXValueGetTypeID())
                && AXValueGetValue(self.0, value_type, &mut out as *mut T as *mut c_void) != 0
        };
        ok.then_some(out)
    }

    /// Copies an attribute of an AXUIElement.
    fn attr(&self, name: &str) -> Option<Cf> {
        let key = Cf::string(name)?;
        let mut value: CFTypeRef = std::ptr::null();
        // SAFETY: valid element and key, out pointer to a local.
        let err = unsafe { AXUIElementCopyAttributeValue(self.0, key.0, &mut value) };
        if err == 0 {
            Cf::new(value)
        } else {
            None
        }
    }

    fn attr_string(&self, name: &str) -> Option<String> {
        self.attr(name)?.to_string()
    }

    /// Copies a parameterized attribute of an AXUIElement.
    fn param_attr(&self, name: &str, param: &Cf) -> Option<Cf> {
        let key = Cf::string(name)?;
        let mut value: CFTypeRef = std::ptr::null();
        // SAFETY: valid element, key and parameter; out pointer to a local.
        let err = unsafe {
            AXUIElementCopyParameterizedAttributeValue(self.0, key.0, param.0, &mut value)
        };
        if err == 0 {
            Cf::new(value)
        } else {
            None
        }
    }
}

fn system_wide() -> Option<Cf> {
    // SAFETY: plain constructor.
    let sys = Cf::new(unsafe { AXUIElementCreateSystemWide() })?;
    // On the system-wide element this sets the timeout for every element.
    // SAFETY: valid element.
    unsafe { AXUIElementSetMessagingTimeout(sys.0, AX_TIMEOUT) };
    Some(sys)
}

/// Chromium and Electron apps build their accessibility tree only when
/// asked. AXManualAccessibility asks for it without the side effects of
/// AXEnhancedUserInterface; other apps ignore it.
fn wake_accessibility(app: &Cf) {
    use std::sync::Mutex;
    static DONE: Mutex<Vec<i32>> = Mutex::new(Vec::new());
    let Some(pid) = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|a| a.processIdentifier())
    else {
        return;
    };
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if done.contains(&pid) {
        return;
    }
    done.push(pid);
    if let Some(key) = Cf::string("AXManualAccessibility") {
        // SAFETY: valid element, key and a static CFBoolean.
        unsafe { AXUIElementSetAttributeValue(app.0, key.0, kCFBooleanTrue) };
    }
}

fn frontmost_app_element() -> Option<Cf> {
    let pid = NSWorkspace::sharedWorkspace()
        .frontmostApplication()?
        .processIdentifier();
    // SAFETY: plain constructor.
    let app = Cf::new(unsafe { AXUIElementCreateApplication(pid) })?;
    // SAFETY: valid element.
    unsafe { AXUIElementSetMessagingTimeout(app.0, AX_TIMEOUT) };
    Some(app)
}

fn focused_element() -> Option<Cf> {
    if let Some(el) = system_wide()?.attr("AXFocusedUIElement") {
        return Some(el);
    }
    // Ask the app in front directly, after waking its accessibility tree.
    let app = frontmost_app_element()?;
    wake_accessibility(&app);
    app.attr("AXFocusedUIElement")
}

/// Web content (Safari, Chrome, Electron) reports its selection as a
/// "text marker range" instead of a plain range.
fn marker_selection(el: &Cf) -> Option<Cf> {
    el.attr("AXSelectedTextMarkerRange")
}

fn is_secure_field(el: &Cf) -> bool {
    let secure = |v: Option<String>| v.as_deref() == Some("AXSecureTextField");
    secure(el.attr_string("AXRole")) || secure(el.attr_string("AXSubrole"))
}

/// Text fields, text areas and editable web content expose a selection range.
fn is_text_element(el: &Cf) -> bool {
    el.attr("AXSelectedTextRange").is_some()
}

fn display_bounds() -> Vec<CGRect> {
    let mut ids = [0u32; 16];
    let mut count = 0u32;
    // SAFETY: buffer and count pointer are valid.
    let err = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    if err != 0 {
        return Vec::new();
    }
    ids[..count as usize]
        .iter()
        // SAFETY: display ids come from the system.
        .map(|id| unsafe { CGDisplayBounds(*id) })
        .collect()
}

/// The focused window is in macOS full-screen mode or covers a whole display.
fn front_window_fullscreen(sys: &Cf) -> bool {
    let Some(window) = sys
        .attr("AXFocusedApplication")
        .and_then(|app| app.attr("AXFocusedWindow"))
    else {
        return false;
    };
    if window.attr("AXFullScreen").and_then(|v| v.to_bool()) == Some(true) {
        return true;
    }
    let pos = window
        .attr("AXPosition")
        .and_then(|v| v.ax_value::<CGPoint>(AX_POINT));
    let size = window
        .attr("AXSize")
        .and_then(|v| v.ax_value::<CGSize>(AX_SIZE));
    let (Some(pos), Some(size)) = (pos, size) else {
        return false;
    };
    display_bounds().iter().any(|d| {
        (pos.x - d.origin.x).abs() < 1.0
            && (pos.y - d.origin.y).abs() < 1.0
            && (size.width - d.size.width).abs() < 1.0
            && (size.height - d.size.height).abs() < 1.0
    })
}

pub fn focus() -> Focus {
    let mut focus = Focus::default();
    if let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() {
        focus.own_app = app.processIdentifier() == std::process::id() as i32;
        focus.app_id = app.bundleIdentifier().map(|id| id.to_string());
    }
    // SAFETY: plain C function without arguments.
    focus.secure = unsafe { IsSecureEventInputEnabled() } != 0;
    let Some(sys) = system_wide() else {
        return focus;
    };
    let element = sys.attr("AXFocusedUIElement");
    if let Some(el) = &element {
        focus.secure |= is_secure_field(el);
    }
    // The full-screen probe costs several AX calls: skip it in text fields.
    focus.fullscreen_no_text =
        !element.as_ref().is_some_and(is_text_element) && front_window_fullscreen(&sys);
    focus
}

fn bounds_for(el: &Cf, range: CFRange) -> Option<CGRect> {
    // SAFETY: `range` lives during the call; AXValueCreate copies it.
    let param =
        Cf::new(unsafe { AXValueCreate(AX_RANGE, &range as *const CFRange as *const c_void) })?;
    let key = Cf::string("AXBoundsForRange")?;
    let mut value: CFTypeRef = std::ptr::null();
    // SAFETY: valid element, key and parameter; out pointer to a local.
    let err =
        unsafe { AXUIElementCopyParameterizedAttributeValue(el.0, key.0, param.0, &mut value) };
    if err != 0 {
        return None;
    }
    Cf::new(value)?.ax_value::<CGRect>(AX_RECT)
}

fn to_rect(r: CGRect) -> Rect {
    Rect {
        x: r.origin.x,
        y: r.origin.y,
        w: r.size.width,
        h: r.size.height,
    }
}

pub fn caret_rect() -> Option<Rect> {
    let el = focused_element()?;
    if is_secure_field(&el) {
        return None;
    }
    let Some(sel) = el
        .attr("AXSelectedTextRange")
        .and_then(|v| v.ax_value::<CFRange>(AX_RANGE))
    else {
        return marker_bounds(&el);
    };
    // A selection: its own bounds.
    if sel.length > 0 {
        return bounds_for(&el, sel).map(to_rect);
    }
    // An empty range often has no bounds; the character before the caret
    // does. Its right edge is where the caret is.
    if sel.location > 0 {
        let before = CFRange {
            location: sel.location - 1,
            length: 1,
        };
        if let Some(r) = bounds_for(&el, before).filter(|r| r.size.height > 2.0) {
            return Some(Rect {
                x: r.origin.x + r.size.width,
                w: 1.0,
                ..to_rect(r)
            });
        }
    }
    bounds_for(&el, sel).map(to_rect)
}

fn marker_bounds(el: &Cf) -> Option<Rect> {
    let range = marker_selection(el)?;
    el.param_attr("AXBoundsForTextMarkerRange", &range)?
        .ax_value::<CGRect>(AX_RECT)
        .map(to_rect)
}

pub fn selected_text() -> Option<String> {
    let el = focused_element()?;
    if is_secure_field(&el) {
        return None;
    }
    if let Some(text) = el.attr_string("AXSelectedText") {
        return Some(text);
    }
    if let Some(text) = marker_text(&el) {
        return Some(text);
    }
    // Chromium and Electron may expose text only after being asked once;
    // the next selection will be readable.
    if let Some(app) = frontmost_app_element() {
        wake_accessibility(&app);
    }
    None
}

fn marker_text(el: &Cf) -> Option<String> {
    let range = marker_selection(el)?;
    el.param_attr("AXStringForTextMarkerRange", &range)?
        .to_string()
}
