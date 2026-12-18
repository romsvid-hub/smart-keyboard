//! Recently used symbols, stored as a small JSON list next to the settings.
//! This and settings.json are the only files the app writes.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Manager};

const FILE_NAME: &str = "recent.json";
pub const MAX_RECENT: usize = 21; // three rows of seven keys
const MAX_SYMBOL_CHARS: usize = 8;

/// A valid symbol is short and has no control characters.
pub fn is_valid_symbol(symbol: &str) -> bool {
    let count = symbol.chars().count();
    (1..=MAX_SYMBOL_CHARS).contains(&count) && !symbol.chars().any(char::is_control)
}

/// Moves `symbol` to the front, removes duplicates and trims the list.
pub fn push_front(list: &[String], symbol: &str) -> Vec<String> {
    std::iter::once(symbol.to_string())
        .chain(list.iter().filter(|s| *s != symbol).cloned())
        .take(MAX_RECENT)
        .collect()
}

fn parse(text: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(text)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| is_valid_symbol(s))
        .take(MAX_RECENT)
        .collect()
}

pub struct RecentStore {
    path: PathBuf,
    list: Mutex<Vec<String>>,
}

impl RecentStore {
    pub fn load(app: &AppHandle) -> io::Result<Self> {
        let dir = app
            .path()
            .app_config_dir()
            .map_err(|e| io::Error::other(e.to_string()))?;
        fs::create_dir_all(&dir)?;
        let path = dir.join(FILE_NAME);
        let list = fs::read_to_string(&path)
            .map(|t| parse(&t))
            .unwrap_or_default();
        Ok(Self {
            path,
            list: Mutex::new(list),
        })
    }

    pub fn get(&self) -> Vec<String> {
        self.list.lock().expect("recent lock poisoned").clone()
    }

    pub fn push(&self, symbol: &str) -> io::Result<Vec<String>> {
        let mut list = self.list.lock().expect("recent lock poisoned");
        let next = push_front(&list, symbol);
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string(&next)?)?;
        fs::rename(&tmp, &self.path)?;
        *list = next.clone();
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_moves_to_front_without_duplicates() {
        let list = vec!["€".to_string(), "₴".to_string(), "~".to_string()];
        assert_eq!(push_front(&list, "~"), vec!["~", "€", "₴"]);
        assert_eq!(push_front(&list, "→"), vec!["→", "€", "₴", "~"]);
    }

    #[test]
    fn list_is_capped() {
        let list: Vec<String> = (0..MAX_RECENT).map(|i| i.to_string()).collect();
        let next = push_front(&list, "x");
        assert_eq!(next.len(), MAX_RECENT);
        assert_eq!(next[0], "x");
    }

    #[test]
    fn validation() {
        assert!(is_valid_symbol("₴"));
        assert!(is_valid_symbol("zł"));
        assert!(is_valid_symbol("\u{00a0}"));
        assert!(!is_valid_symbol(""));
        assert!(!is_valid_symbol("\n"));
        assert!(!is_valid_symbol("too long text here"));
    }

    #[test]
    fn parse_drops_junk() {
        assert_eq!(parse(r#"["€", "", "\n", "₴"]"#), vec!["€", "₴"]);
        assert!(parse("not json").is_empty());
    }
}
