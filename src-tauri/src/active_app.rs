//! Remembers which app the user was working in before the symbols popover
//! opened, so a symbol can be pasted back there.
//!
//! macOS: the frontmost app at the moment the popover opens (clicking the
//! menu bar does not change the frontmost app).
//! Windows: clicking the tray makes the taskbar the foreground window, so a
//! WinEvent hook keeps track of the last real foreground window instead.

#[cfg(target_os = "macos")]
mod imp {
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::time::{Duration, Instant};

    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};

    static REMEMBERED_PID: AtomicI32 = AtomicI32::new(0);

    fn frontmost_pid() -> Option<i32> {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        Some(app.processIdentifier())
    }

    pub fn init() {}

    /// Call right before showing the popover.
    pub fn remember() {
        let own = std::process::id() as i32;
        if let Some(pid) = frontmost_pid().filter(|p| *p != own) {
            REMEMBERED_PID.store(pid, Ordering::SeqCst);
        }
    }

    pub fn has_target() -> bool {
        REMEMBERED_PID.load(Ordering::SeqCst) != 0
    }

    /// True if the remembered app is in front right now.
    pub fn target_is_frontmost() -> bool {
        let pid = REMEMBERED_PID.load(Ordering::SeqCst);
        pid != 0 && frontmost_pid() == Some(pid)
    }

    /// Activates the remembered app and waits until it is frontmost.
    pub fn restore(timeout: Duration) -> bool {
        let pid = REMEMBERED_PID.load(Ordering::SeqCst);
        if pid == 0 {
            return false;
        }
        let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
            return false;
        };
        app.activateWithOptions(NSApplicationActivationOptions::empty());
        let start = Instant::now();
        while start.elapsed() < timeout {
            if frontmost_pid() == Some(pid) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        false
    }
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetClassNameW, GetForegroundWindow, GetMessageW,
        GetWindowThreadProcessId, IsWindow, SetForegroundWindow, TranslateMessage,
        EVENT_SYSTEM_FOREGROUND, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    };

    static LAST_FOREGROUND: AtomicIsize = AtomicIsize::new(0);

    /// Taskbar and tray overflow windows: never a paste target.
    fn is_shell_window(hwnd: HWND) -> bool {
        let mut buf = [0u16; 64];
        // SAFETY: valid buffer, hwnd from the system.
        let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
        let class = String::from_utf16_lossy(&buf[..len]);
        matches!(
            class.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "Windows.UI.Core.CoreWindow"
        )
    }

    fn consider(hwnd: HWND) {
        if hwnd.0.is_null() || is_shell_window(hwnd) {
            return;
        }
        let mut pid = 0u32;
        // SAFETY: valid out pointer.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid != std::process::id() {
            LAST_FOREGROUND.store(hwnd.0 as isize, Ordering::SeqCst);
        }
    }

    unsafe extern "system" fn on_foreground(
        _hook: HWINEVENTHOOK,
        _event: u32,
        hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        consider(hwnd);
    }

    /// Starts the foreground tracker on its own thread with a message loop.
    pub fn init() {
        // SAFETY: GetForegroundWindow has no preconditions.
        consider(unsafe { GetForegroundWindow() });
        std::thread::spawn(|| unsafe {
            let _hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(on_foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    }

    pub fn remember() {}

    fn target() -> Option<HWND> {
        let raw = LAST_FOREGROUND.load(Ordering::SeqCst);
        let hwnd = HWND(raw as *mut _);
        // SAFETY: IsWindow accepts any value.
        (raw != 0 && unsafe { IsWindow(Some(hwnd)) }.as_bool()).then_some(hwnd)
    }

    pub fn has_target() -> bool {
        target().is_some()
    }

    /// True if the remembered window is in the foreground right now.
    pub fn target_is_frontmost() -> bool {
        // SAFETY: no preconditions.
        target().is_some_and(|hwnd| unsafe { GetForegroundWindow() } == hwnd)
    }

    pub fn restore(timeout: Duration) -> bool {
        let Some(hwnd) = target() else {
            return false;
        };
        // SAFETY: hwnd checked with IsWindow. Works because our window is
        // in the foreground at this moment, which allows the switch.
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
        let start = Instant::now();
        while start.elapsed() < timeout {
            if unsafe { GetForegroundWindow() } == hwnd {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        false
    }
}

pub use imp::{has_target, init, remember, restore, target_is_frontmost};
