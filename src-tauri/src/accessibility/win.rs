//! Windows: UI Automation, plus GetGUIThreadInfo for classic Win32 edit
//! controls that draw a system caret.
//!
//! UI Automation is used from the typing thread only; each thread that
//! calls in gets its own COM initialization and automation object.

use ::windows::core::PWSTR;
use ::windows::Win32::Foundation::{CloseHandle, POINT};
use ::windows::Win32::Graphics::Gdi::ClientToScreen;
use ::windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, SAFEARRAY,
};
use ::windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetUBound, SafeArrayUnaccessData,
};
use ::windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use ::windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTextPattern2, IUIAutomationTextRange, TextUnit_Character,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_TextPattern2Id, UIA_TextPatternId,
};
use ::windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, GUITHREADINFO,
};

use super::Focus;
use crate::hint_window::Rect;

thread_local! {
    static UIA: Option<IUIAutomation> = unsafe {
        // S_FALSE (already initialized) is fine too.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()
    };
}

fn focused_element() -> Option<IUIAutomationElement> {
    UIA.with(|uia| {
        // SAFETY: COM call on an initialized automation object.
        uia.as_ref()
            .and_then(|u| unsafe { u.GetFocusedElement() }.ok())
    })
}

fn is_password(el: &IUIAutomationElement) -> bool {
    // SAFETY: COM call on a live element.
    unsafe { el.CurrentIsPassword() }.is_ok_and(|b| b.as_bool())
}

fn is_text_element(el: &IUIAutomationElement) -> bool {
    // SAFETY: COM calls on a live element.
    unsafe {
        let ty = el.CurrentControlType();
        ty == Ok(UIA_EditControlTypeId)
            || ty == Ok(UIA_DocumentControlTypeId)
            || el
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .is_ok()
    }
}

/// File name of the foreground process, e.g. "notepad.exe".
fn foreground_process() -> (Option<String>, u32) {
    // SAFETY: plain Win32 calls with valid buffers; the handle is closed.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        if pid == 0 {
            return (None, 0);
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (None, pid);
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok {
            return (None, pid);
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = path.rsplit(['\\', '/']).next().map(str::to_string);
        (name, pid)
    }
}

pub fn focus() -> Focus {
    let (app_id, pid) = foreground_process();
    let element = focused_element();
    let secure = element.as_ref().is_some_and(is_password);
    // SAFETY: no preconditions.
    let state = unsafe { SHQueryUserNotificationState() };
    let fullscreen_no_text = match state {
        Ok(QUNS_RUNNING_D3D_FULL_SCREEN) => true,
        Ok(QUNS_BUSY) => !element.as_ref().is_some_and(is_text_element),
        _ => false,
    };
    Focus {
        app_id,
        own_app: pid == std::process::id(),
        secure,
        fullscreen_no_text,
    }
}

/// Reads the (x, y, w, h) doubles UI Automation returns for a text range.
fn first_rect(range: &IUIAutomationTextRange) -> Option<Rect> {
    // SAFETY: the SAFEARRAY comes from UIA; we read it within its bounds
    // and destroy it once.
    unsafe {
        let array: *mut SAFEARRAY = range.GetBoundingRectangles().ok()?;
        if array.is_null() {
            return None;
        }
        let upper = SafeArrayGetUBound(array, 1).unwrap_or(-1);
        let mut rect = None;
        if upper >= 3 {
            let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
            if SafeArrayAccessData(array, &mut data).is_ok() {
                let v = std::slice::from_raw_parts(data as *const f64, 4);
                rect = Some(Rect {
                    x: v[0],
                    y: v[1],
                    w: v[2],
                    h: v[3],
                });
                let _ = SafeArrayUnaccessData(array);
            }
        }
        let _ = SafeArrayDestroy(array);
        rect
    }
}

/// System caret of classic Win32 controls (Notepad, many dialogs).
fn system_caret() -> Option<Rect> {
    // SAFETY: valid struct with cbSize set; window handle from the system.
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(thread, &mut info).ok()?;
        let r = info.rcCaret;
        if info.hwndCaret.0.is_null() || r.bottom <= r.top {
            return None;
        }
        let mut p = POINT {
            x: r.left,
            y: r.top,
        };
        if !ClientToScreen(info.hwndCaret, &mut p).as_bool() {
            return None;
        }
        Some(Rect {
            x: p.x as f64,
            y: p.y as f64,
            w: (r.right - r.left).max(1) as f64,
            h: (r.bottom - r.top) as f64,
        })
    }
}

/// UI Automation caret (browsers, WPF, UWP, Office).
fn uia_caret(el: &IUIAutomationElement) -> Option<Rect> {
    // SAFETY: COM calls on live objects.
    unsafe {
        let pattern = el
            .GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
            .ok()?;
        let mut active = ::windows::core::BOOL::default();
        let range = pattern.GetCaretRange(&mut active).ok()?;
        if let Some(r) = first_rect(&range) {
            return Some(r);
        }
        // An empty range often has no rectangle: use the next character.
        range.ExpandToEnclosingUnit(TextUnit_Character).ok()?;
        first_rect(&range).map(|r| Rect { w: 1.0, ..r })
    }
}

pub fn caret_rect() -> Option<Rect> {
    if let Some(r) = system_caret() {
        return Some(r);
    }
    let el = focused_element()?;
    if is_password(&el) {
        return None;
    }
    uia_caret(&el)
}

pub fn selected_text() -> Option<String> {
    let el = focused_element()?;
    if is_password(&el) {
        return None;
    }
    // SAFETY: COM calls on live objects.
    unsafe {
        let pattern = el
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .ok()?;
        let ranges = pattern.GetSelection().ok()?;
        if ranges.Length().ok()? < 1 {
            return None;
        }
        let text = ranges
            .GetElement(0)
            .ok()?
            .GetText(super::MAX_SELECTION_CHARS as i32 + 1)
            .ok()?;
        Some(text.to_string())
    }
}
