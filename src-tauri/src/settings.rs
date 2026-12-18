//! User settings: a small JSON file in the OS config directory.
//!
//! macOS:   ~/Library/Application Support/<identifier>/settings.json
//! Windows: %APPDATA%\<identifier>\settings.json
//!
//! Only settings live here. Typed text is never written to disk.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const FILE_NAME: &str = "settings.json";
const MAX_EXCLUDED_APPS: usize = 200;
const MAX_APP_ID_LEN: usize = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Uk,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CorrectionMode {
    /// Show a hint; the user fixes the word with a click (default).
    #[default]
    Manual,
    /// Replace the word automatically at the word boundary.
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SymbolAction {
    /// Copy the symbol to the clipboard (default).
    #[default]
    Copy,
    /// Paste the symbol into the previously active field.
    Paste,
}

/// Global shortcut that fixes the selected text (or the shown hint).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FixHotkey {
    /// Ctrl+Option+K on macOS, Ctrl+Alt+K on Windows (default).
    #[default]
    CtrlAltK,
    CtrlShiftK,
    Off,
}

impl FixHotkey {
    /// Whether a key press is this hotkey.
    pub fn matches(self, key: &crate::input_listener::RawKey) -> bool {
        if key.code != crate::input_listener::KEY_K {
            return false;
        }
        let (ctrl, alt, shift) = (key.ctrl, key.alt, key.shift);
        match self {
            FixHotkey::CtrlAltK => ctrl && alt && !shift,
            FixHotkey::CtrlShiftK => ctrl && shift && !alt,
            FixHotkey::Off => false,
        }
    }

    /// Accelerator string for the global shortcut plugin.
    pub fn accelerator(self) -> Option<&'static str> {
        match self {
            FixHotkey::CtrlAltK => Some("Control+Alt+KeyK"),
            FixHotkey::CtrlShiftK => Some("Control+Shift+KeyK"),
            FixHotkey::Off => None,
        }
    }
}

/// All user-facing settings. Defaults follow docs/CONCEPT.md, section 6.
///
/// `#[serde(default)]` lets older or partial files load: missing fields
/// fall back to their defaults, unknown fields are ignored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    // General
    pub language: Language,
    pub launch_at_login: bool,
    pub sound_enabled: bool,
    /// 0..=100
    pub sound_volume: u8,
    pub correction_mode: CorrectionMode,
    pub symbol_action: SymbolAction,
    /// Show the hint after text in the wrong layout is selected.
    pub selection_fix: bool,
    pub fix_hotkey: FixHotkey,

    // Advanced
    /// Detection is off in terminals and code editors.
    pub disable_in_dev_apps: bool,
    /// Detection pauses while a full-screen game is in front.
    pub pause_in_fullscreen: bool,
    /// User exclusions: bundle ids (macOS) or process names (Windows).
    pub excluded_apps: Vec<String>,

    // Internal
    pub onboarding_completed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::Uk,
            launch_at_login: true,
            sound_enabled: true,
            sound_volume: 30,
            correction_mode: CorrectionMode::Manual,
            symbol_action: SymbolAction::Copy,
            selection_fix: true,
            fix_hotkey: FixHotkey::CtrlAltK,
            disable_in_dev_apps: true,
            pause_in_fullscreen: true,
            excluded_apps: Vec::new(),
            onboarding_completed: false,
        }
    }
}

impl Settings {
    /// Clamps values and cleans up the exclusion list.
    pub fn sanitized(mut self) -> Self {
        self.sound_volume = self.sound_volume.min(100);

        let mut seen = std::collections::HashSet::new();
        self.excluded_apps = self
            .excluded_apps
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.chars().count() <= MAX_APP_ID_LEN)
            .filter(|s| seen.insert(s.to_lowercase()))
            .take(MAX_EXCLUDED_APPS)
            .collect();
        self
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("cannot resolve the settings folder: {0}")]
    Path(#[from] tauri::Error),
    #[error("cannot write settings: {0}")]
    Io(#[from] io::Error),
    #[error("cannot encode settings: {0}")]
    Json(#[from] serde_json::Error),
}

/// Parses a settings file. Broken JSON yields `None`.
pub fn parse(text: &str) -> Option<Settings> {
    serde_json::from_str::<Settings>(text)
        .ok()
        .map(Settings::sanitized)
}

/// Writes to a temp file first, then renames, so a crash never leaves a
/// half-written settings file behind.
fn write_atomic(path: &Path, settings: &Settings) -> Result<(), SettingsError> {
    let json = serde_json::to_string_pretty(settings)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Managed state that owns the settings and their file.
pub struct SettingsStore {
    path: PathBuf,
    current: Mutex<Settings>,
}

impl SettingsStore {
    pub fn load(app: &AppHandle) -> Result<Self, SettingsError> {
        let dir = app.path().app_config_dir()?;
        fs::create_dir_all(&dir)?;
        Self::load_from(dir.join(FILE_NAME))
    }

    fn load_from(path: PathBuf) -> Result<Self, SettingsError> {
        let settings = match fs::read_to_string(&path) {
            Ok(text) => parse(&text).unwrap_or_else(|| {
                // Keep the broken file for inspection instead of silently losing it.
                let _ = fs::copy(&path, path.with_extension("json.bak"));
                Settings::default()
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(e.into()),
        };
        // Make sure the file exists and is normalized.
        write_atomic(&path, &settings)?;
        Ok(Self {
            path,
            current: Mutex::new(settings),
        })
    }

    pub fn get(&self) -> Settings {
        self.current.lock().expect("settings lock poisoned").clone()
    }

    /// Sanitizes, saves to disk and returns the stored value.
    pub fn update(&self, new: Settings) -> Result<Settings, SettingsError> {
        let new = new.sanitized();
        let mut current = self.current.lock().expect("settings lock poisoned");
        write_atomic(&self.path, &new)?;
        *current = new.clone();
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_matches_only_its_own_modifiers() {
        use crate::input_listener::{RawKey, KEY_K};
        let k = |ctrl, alt, shift| RawKey {
            code: KEY_K,
            shift,
            caps_lock: false,
            modifier: true,
            ctrl,
            alt,
            selects: false,
            special: None,
            ch: None,
            layout_id: None,
        };
        assert!(FixHotkey::CtrlAltK.matches(&k(true, true, false)));
        // Ctrl+K alone is "delete to end of line" on macOS: not the hotkey.
        assert!(!FixHotkey::CtrlAltK.matches(&k(true, false, false)));
        assert!(!FixHotkey::CtrlAltK.matches(&k(true, true, true)));
        assert!(FixHotkey::CtrlShiftK.matches(&k(true, false, true)));
        assert!(!FixHotkey::Off.matches(&k(true, true, false)));
        let other = RawKey {
            code: KEY_K + 1,
            ..k(true, true, false)
        };
        assert!(!FixHotkey::CtrlAltK.matches(&other));
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sk-settings-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_match_concept() {
        let s = Settings::default();
        assert_eq!(s.language, Language::Uk);
        assert!(s.launch_at_login);
        assert!(s.sound_enabled);
        assert_eq!(s.correction_mode, CorrectionMode::Manual);
        assert_eq!(s.symbol_action, SymbolAction::Copy);
        assert!(s.selection_fix);
        assert_eq!(s.fix_hotkey, FixHotkey::CtrlAltK);
        assert!(s.disable_in_dev_apps);
        assert!(s.pause_in_fullscreen);
        assert!(s.excluded_apps.is_empty());
        assert!(!s.onboarding_completed);
    }

    #[test]
    fn partial_file_keeps_defaults_for_missing_fields() {
        let s = parse(r#"{ "language": "en", "unknownField": 1 }"#).unwrap();
        assert_eq!(s.language, Language::En);
        assert!(s.launch_at_login);
        assert_eq!(s.sound_volume, 30);
    }

    #[test]
    fn broken_json_is_rejected() {
        assert!(parse("{ not json").is_none());
    }

    #[test]
    fn volume_is_clamped_and_exclusions_cleaned() {
        let s = parse(
            r#"{ "soundVolume": 250, "excludedApps": [" com.apple.Notes ", "", "COM.APPLE.NOTES", "notepad.exe"] }"#,
        )
        .unwrap();
        assert_eq!(s.sound_volume, 100);
        assert_eq!(s.excluded_apps, vec!["com.apple.Notes", "notepad.exe"]);
    }

    #[test]
    fn round_trip_through_disk() {
        let dir = temp_dir("roundtrip");
        let path = dir.join(FILE_NAME);

        let store = SettingsStore::load_from(path.clone()).unwrap();
        assert!(path.exists(), "first run writes the defaults");

        let mut s = store.get();
        s.language = Language::En;
        s.sound_volume = 55;
        store.update(s).unwrap();

        let reloaded = SettingsStore::load_from(path).unwrap();
        assert_eq!(reloaded.get().language, Language::En);
        assert_eq!(reloaded.get().sound_volume, 55);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn broken_file_falls_back_to_defaults_and_keeps_backup() {
        let dir = temp_dir("broken");
        let path = dir.join(FILE_NAME);
        fs::write(&path, "{{{{").unwrap();

        let store = SettingsStore::load_from(path.clone()).unwrap();
        assert_eq!(store.get(), Settings::default());
        assert!(path.with_extension("json.bak").exists());
        let _ = fs::remove_dir_all(dir);
    }
}
