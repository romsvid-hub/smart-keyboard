//! Where detection stays off (docs/CONCEPT.md, 3.5):
//! password fields (always), our own windows, terminals and code editors
//! (setting), full-screen games (setting) and the user's excluded apps.
//!
//! Pure logic; the focus itself comes from the accessibility module.

use crate::accessibility::Focus;
use crate::settings::Settings;

/// Terminals and code editors. macOS: bundle ids (a trailing '*' matches a
/// prefix). Windows: process file names, compared without case.
#[cfg(not(windows))]
const DEV_APPS: &[&str] = &[
    // Terminals
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "dev.warp.Warp-Stable",
    "dev.warp.Warp",
    "net.kovidgoyal.kitty",
    "org.alacritty",
    "io.alacritty",
    "com.mitchellh.ghostty",
    "co.zeit.hyper",
    "com.github.wez.wezterm",
    "org.tabby",
    // Code editors and IDEs
    "com.microsoft.VSCode",
    "com.microsoft.VSCodeInsiders",
    "com.vscodium",
    "com.todesktop.230313mzl4w4u92", // Cursor
    "com.exafunction.windsurf",
    "dev.zed.Zed",
    "dev.zed.Zed-Preview",
    "com.sublimetext.*",
    "com.panic.Nova",
    "com.apple.dt.Xcode",
    "com.jetbrains.*",
    "com.google.android.studio",
    "org.vim.MacVim",
    "com.qvacua.VimR",
    "com.barebones.bbedit",
];

#[cfg(windows)]
const DEV_APPS: &[&str] = &[
    // Terminals
    "WindowsTerminal.exe",
    "OpenConsole.exe",
    "conhost.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "mintty.exe",
    "alacritty.exe",
    "wezterm-gui.exe",
    "Tabby.exe",
    "putty.exe",
    "kitty.exe",
    // Code editors and IDEs
    "Code.exe",
    "Code - Insiders.exe",
    "VSCodium.exe",
    "Cursor.exe",
    "Windsurf.exe",
    "Zed.exe",
    "sublime_text.exe",
    "devenv.exe",
    "idea64.exe",
    "pycharm64.exe",
    "webstorm64.exe",
    "phpstorm64.exe",
    "rider64.exe",
    "clion64.exe",
    "goland64.exe",
    "rubymine64.exe",
    "datagrip64.exe",
    "rustrover64.exe",
    "studio64.exe",
    "gvim.exe",
    "nvim-qt.exe",
];

/// Why detection is off right now, for the log and the tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Secure,
    OwnApp,
    DevApp,
    Fullscreen,
    UserExcluded,
}

fn matches(pattern: &str, app_id: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => app_id.to_lowercase().starts_with(&prefix.to_lowercase()),
        None => pattern.eq_ignore_ascii_case(app_id),
    }
}

pub fn is_dev_app(app_id: &str) -> bool {
    DEV_APPS.iter().any(|p| matches(p, app_id))
}

/// None: detection may run. Some(reason): stay quiet.
pub fn check(focus: &Focus, settings: &Settings) -> Option<Reason> {
    if focus.secure {
        return Some(Reason::Secure);
    }
    if focus.own_app {
        return Some(Reason::OwnApp);
    }
    if settings.pause_in_fullscreen && focus.fullscreen_no_text {
        return Some(Reason::Fullscreen);
    }
    let app = focus.app_id.as_deref()?;
    if settings.disable_in_dev_apps && is_dev_app(app) {
        return Some(Reason::DevApp);
    }
    if settings.excluded_apps.iter().any(|p| matches(p, app)) {
        return Some(Reason::UserExcluded);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn focus(app: &str) -> Focus {
        Focus {
            app_id: Some(app.to_string()),
            ..Focus::default()
        }
    }

    #[cfg(not(windows))]
    const TERMINAL: &str = "com.apple.Terminal";
    #[cfg(windows)]
    const TERMINAL: &str = "WindowsTerminal.exe";
    #[cfg(not(windows))]
    const IDE: &str = "com.jetbrains.intellij";
    #[cfg(windows)]
    const IDE: &str = "IDEA64.EXE";

    #[test]
    fn regular_app_is_allowed() {
        assert_eq!(check(&focus("com.apple.Notes"), &Settings::default()), None);
        assert_eq!(check(&Focus::default(), &Settings::default()), None);
    }

    #[test]
    fn passwords_are_always_excluded() {
        let s = Settings {
            disable_in_dev_apps: false,
            pause_in_fullscreen: false,
            ..Settings::default()
        };
        let f = Focus {
            secure: true,
            ..focus("com.apple.Notes")
        };
        assert_eq!(check(&f, &s), Some(Reason::Secure));
    }

    #[test]
    fn own_windows_are_excluded() {
        let f = Focus {
            own_app: true,
            ..Focus::default()
        };
        assert_eq!(check(&f, &Settings::default()), Some(Reason::OwnApp));
    }

    #[test]
    fn dev_apps_follow_the_setting() {
        let mut s = Settings::default();
        assert_eq!(check(&focus(TERMINAL), &s), Some(Reason::DevApp));
        assert_eq!(check(&focus(IDE), &s), Some(Reason::DevApp));
        s.disable_in_dev_apps = false;
        assert_eq!(check(&focus(TERMINAL), &s), None);
    }

    #[test]
    fn fullscreen_follows_the_setting() {
        let mut s = Settings::default();
        let f = Focus {
            fullscreen_no_text: true,
            ..focus("com.example.game")
        };
        assert_eq!(check(&f, &s), Some(Reason::Fullscreen));
        s.pause_in_fullscreen = false;
        assert_eq!(check(&f, &s), None);
    }

    #[test]
    fn user_list_ignores_case_and_supports_prefix() {
        let s = Settings {
            excluded_apps: vec!["COM.TINYSPECK.slackmacgap".into(), "org.telegram.*".into()],
            ..Settings::default()
        };
        assert_eq!(
            check(&focus("com.tinyspeck.slackmacgap"), &s),
            Some(Reason::UserExcluded)
        );
        assert_eq!(
            check(&focus("org.telegram.desktop"), &s),
            Some(Reason::UserExcluded)
        );
        assert_eq!(check(&focus("com.apple.Notes"), &s), None);
    }
}
