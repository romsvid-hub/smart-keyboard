//! Recently used symbols, stored as a small JSON list next to the settings.
//! This and settings.json are the only files the app writes.
//!
//! Each symbol keeps the day it was last used. Symbols not used for
//! `MAX_AGE_DAYS` drop out, so after a long break the symbols window opens
//! on Typography again.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const FILE_NAME: &str = "recent.json";
pub const MAX_RECENT: usize = 21; // three rows of seven keys
const MAX_SYMBOL_CHARS: usize = 8;
/// A symbol not used for this long is no longer "recent".
const MAX_AGE_DAYS: u64 = 30;
const DAY_SECS: u64 = 24 * 60 * 60;

/// A valid symbol is short and has no control characters.
pub fn is_valid_symbol(symbol: &str) -> bool {
    let count = symbol.chars().count();
    (1..=MAX_SYMBOL_CHARS).contains(&count) && !symbol.chars().any(char::is_control)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(rename = "s")]
    pub symbol: String,
    /// Last use, in whole days since 1970 (no finer time is kept).
    #[serde(rename = "d")]
    pub day: u64,
}

/// Older files stored plain strings.
#[derive(Deserialize)]
#[serde(untagged)]
enum Stored {
    Entry(Entry),
    Plain(String),
}

fn today() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() / DAY_SECS)
        .unwrap_or(0)
}

fn fresh(entry: &Entry, today: u64) -> bool {
    today.saturating_sub(entry.day) < MAX_AGE_DAYS
}

/// Moves `symbol` to the front, removes duplicates and old symbols, and
/// trims the list.
pub fn push_front(list: &[Entry], symbol: &str, today: u64) -> Vec<Entry> {
    std::iter::once(Entry {
        symbol: symbol.to_string(),
        day: today,
    })
    .chain(
        list.iter()
            .filter(|e| e.symbol != symbol && fresh(e, today))
            .cloned(),
    )
    .take(MAX_RECENT)
    .collect()
}

fn parse(text: &str, today: u64) -> Vec<Entry> {
    serde_json::from_str::<Vec<Stored>>(text)
        .unwrap_or_default()
        .into_iter()
        .map(|s| match s {
            Stored::Entry(e) => e,
            // No date in the old format: count it as used today.
            Stored::Plain(symbol) => Entry { symbol, day: today },
        })
        .filter(|e| is_valid_symbol(&e.symbol))
        .take(MAX_RECENT)
        .collect()
}

fn symbols(list: &[Entry], today: u64) -> Vec<String> {
    list.iter()
        .filter(|e| fresh(e, today))
        .map(|e| e.symbol.clone())
        .collect()
}

pub struct RecentStore {
    path: PathBuf,
    list: Mutex<Vec<Entry>>,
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
            .map(|t| parse(&t, today()))
            .unwrap_or_default();
        Ok(Self {
            path,
            list: Mutex::new(list),
        })
    }

    /// Symbols used in the last `MAX_AGE_DAYS`, newest first.
    pub fn get(&self) -> Vec<String> {
        symbols(&self.list.lock().expect("recent lock poisoned"), today())
    }

    pub fn push(&self, symbol: &str) -> io::Result<Vec<String>> {
        let mut list = self.list.lock().expect("recent lock poisoned");
        let today = today();
        let next = push_front(&list, symbol, today);
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string(&next)?)?;
        fs::rename(&tmp, &self.path)?;
        *list = next;
        Ok(symbols(&list, today))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 20_000;

    fn entries(list: &[&str], day: u64) -> Vec<Entry> {
        list.iter()
            .map(|s| Entry {
                symbol: s.to_string(),
                day,
            })
            .collect()
    }

    fn names(list: &[Entry]) -> Vec<&str> {
        list.iter().map(|e| e.symbol.as_str()).collect()
    }

    #[test]
    fn push_moves_to_front_without_duplicates() {
        let list = entries(&["€", "₴", "~"], DAY);
        assert_eq!(names(&push_front(&list, "~", DAY)), vec!["~", "€", "₴"]);
        assert_eq!(
            names(&push_front(&list, "→", DAY)),
            vec!["→", "€", "₴", "~"]
        );
    }

    #[test]
    fn list_is_capped() {
        let list: Vec<Entry> = (0..MAX_RECENT)
            .map(|i| Entry {
                symbol: i.to_string(),
                day: DAY,
            })
            .collect();
        let next = push_front(&list, "x", DAY);
        assert_eq!(next.len(), MAX_RECENT);
        assert_eq!(next[0].symbol, "x");
    }

    #[test]
    fn old_symbols_drop_out() {
        let mut list = entries(&["€"], DAY - MAX_AGE_DAYS);
        list.extend(entries(&["₴"], DAY - 1));
        assert_eq!(symbols(&list, DAY), vec!["₴"]);
        assert_eq!(names(&push_front(&list, "~", DAY)), vec!["~", "₴"]);
        // After a long break nothing is recent.
        assert!(symbols(&list, DAY + MAX_AGE_DAYS).is_empty());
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
    fn parse_drops_junk_and_reads_old_files() {
        assert_eq!(
            names(&parse(r#"["€", "", "\n", "₴"]"#, DAY)),
            vec!["€", "₴"]
        );
        assert_eq!(parse(r#"["€"]"#, DAY)[0].day, DAY);
        let saved = serde_json::to_string(&entries(&["€"], DAY - 3)).unwrap();
        assert_eq!(parse(&saved, DAY), entries(&["€"], DAY - 3));
        assert!(parse("not json", DAY).is_empty());
    }
}
