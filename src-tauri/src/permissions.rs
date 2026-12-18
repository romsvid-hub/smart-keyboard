//! OS permission checks.
//!
//! macOS: posting synthetic key events (paste, word replacement) and reading
//! other apps through the accessibility API need the Accessibility permission.
//! Windows needs no extra permission for this.

#[cfg(target_os = "macos")]
mod macos {
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        // Boolean AXIsProcessTrusted(void); Boolean is an unsigned char.
        fn AXIsProcessTrusted() -> u8;
    }

    pub fn accessibility_trusted() -> bool {
        // SAFETY: plain C function without arguments.
        unsafe { AXIsProcessTrusted() != 0 }
    }

    /// Opens System Settings at Privacy & Security > Accessibility.
    pub fn open_accessibility_settings() {
        let _ = std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .spawn();
    }
}

#[cfg(target_os = "macos")]
pub use macos::{accessibility_trusted, open_accessibility_settings};

#[cfg(not(target_os = "macos"))]
pub fn accessibility_trusted() -> bool {
    true
}

#[cfg(not(target_os = "macos"))]
pub fn open_accessibility_settings() {}
