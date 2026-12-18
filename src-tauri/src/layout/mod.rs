//! Keyboard layouts: which character each physical key produces.
//!
//! Tables are built from the OS at runtime (macOS: TIS + UCKeyTranslate,
//! Windows: ToUnicodeEx, called ahead of time and never inside the hook),
//! so variants like "Ukrainian" and "Ukrainian (Enhanced)" are handled
//! without hard-coded mappings.
//!
//! A physical key is identified by a platform code: the macOS virtual
//! keycode or the Windows scan code. Both stay the same whatever layout
//! is active, which is what lets us re-read a typed word in another layout.

use std::collections::HashMap;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod win;

#[cfg(test)]
pub mod fixtures;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Uk,
    En,
}

impl Lang {
    pub fn other(self) -> Lang {
        match self {
            Lang::Uk => Lang::En,
            Lang::En => Lang::Uk,
        }
    }
}

// --- Text helpers shared by the detector, typing and selection ---------

/// Apostrophes that are part of a word: "п'ять", "don't".
pub fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | 'ʼ' | '`')
}

pub fn is_cyrillic(c: char) -> bool {
    matches!(c, '\u{0400}'..='\u{04FF}')
}

/// The layout a token was typed in, judged by its letters. None for tokens
/// with no letters or with letters of both scripts.
pub fn script(token: &str) -> Option<Lang> {
    let latin = token.chars().any(|c| c.is_ascii_alphabetic());
    let cyrillic = token.chars().any(is_cyrillic);
    match (latin, cyrillic) {
        (true, false) => Some(Lang::En),
        (false, true) => Some(Lang::Uk),
        _ => None,
    }
}

/// Swaps upper and lower case (for text typed with Caps Lock on).
pub fn flip_case(c: char) -> char {
    if c.is_uppercase() {
        c.to_lowercase().next().unwrap_or(c)
    } else {
        c.to_uppercase().next().unwrap_or(c)
    }
}

/// One physical key press: platform key code plus Shift state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyStroke {
    pub code: u16,
    pub shift: bool,
}

/// Characters produced by the keys of one layout.
#[derive(Debug, Clone)]
pub struct KeyLayout {
    /// OS identifier, e.g. "com.apple.keylayout.Ukrainian-PC" or an HKL.
    pub id: String,
    pub lang: Lang,
    by_key: HashMap<KeyStroke, char>,
    by_char: HashMap<char, KeyStroke>,
}

impl KeyLayout {
    pub fn new(
        id: impl Into<String>,
        lang: Lang,
        entries: impl IntoIterator<Item = (KeyStroke, char)>,
    ) -> Self {
        let mut by_key = HashMap::new();
        let mut by_char = HashMap::new();
        for (stroke, ch) in entries {
            if ch.is_control() || ch.is_whitespace() {
                continue;
            }
            by_key.insert(stroke, ch);
            // Prefer the unshifted key when a char appears twice.
            by_char
                .entry(ch)
                .and_modify(|s: &mut KeyStroke| {
                    if s.shift && !stroke.shift {
                        *s = stroke;
                    }
                })
                .or_insert(stroke);
        }
        Self {
            id: id.into(),
            lang,
            by_key,
            by_char,
        }
    }

    pub fn char_for(&self, stroke: KeyStroke) -> Option<char> {
        self.by_key.get(&stroke).copied()
    }

    pub fn stroke_for(&self, ch: char) -> Option<KeyStroke> {
        self.by_char.get(&ch).copied()
    }

    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }
}

/// The Ukrainian and English layouts the user has enabled.
#[derive(Debug, Clone)]
pub struct LayoutPair {
    pub uk: KeyLayout,
    pub en: KeyLayout,
}

impl LayoutPair {
    /// Picks the first enabled Ukrainian and English layouts.
    pub fn from_layouts(layouts: Vec<KeyLayout>) -> Option<Self> {
        let uk = layouts.iter().find(|l| l.lang == Lang::Uk)?.clone();
        let en = layouts.iter().find(|l| l.lang == Lang::En)?.clone();
        Some(Self { uk, en })
    }

    pub fn get(&self, lang: Lang) -> &KeyLayout {
        match lang {
            Lang::Uk => &self.uk,
            Lang::En => &self.en,
        }
    }

    pub fn lang_of(&self, layout_id: &str) -> Option<Lang> {
        if layout_id == self.uk.id {
            Some(Lang::Uk)
        } else if layout_id == self.en.id {
            Some(Lang::En)
        } else {
            None
        }
    }

    /// Renders key strokes as text in the given layout.
    pub fn render(&self, strokes: &[KeyStroke], lang: Lang) -> Option<String> {
        let layout = self.get(lang);
        strokes.iter().map(|s| layout.char_for(*s)).collect()
    }

    /// Re-reads `text`, typed in `from`, as if typed in the other layout.
    /// Returns None if a character cannot be produced by `from`.
    pub fn convert(&self, text: &str, from: Lang) -> Option<String> {
        let src = self.get(from);
        let dst = self.get(from.other());
        text.chars()
            .map(|c| {
                let stroke = src.stroke_for(c)?;
                dst.char_for(stroke)
            })
            .collect()
    }
}

/// Layouts currently enabled in the OS. Empty on unsupported platforms.
/// macOS: must be called on the main thread (TIS requirement).
pub fn enabled_layouts() -> Vec<KeyLayout> {
    #[cfg(target_os = "macos")]
    return macos::enabled_layouts();
    #[cfg(windows)]
    return win::enabled_layouts();
    #[allow(unreachable_code)]
    Vec::new()
}

#[cfg(windows)]
pub use win::hkl_id as win_layout_id;

/// Identifier of the layout that is active right now.
/// macOS: the current input source id. Windows: the foreground thread's HKL.
pub fn current_layout_id() -> Option<String> {
    #[cfg(target_os = "macos")]
    return macos::current_layout_id();
    #[cfg(windows)]
    return win::current_layout_id();
    #[allow(unreachable_code)]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> LayoutPair {
        fixtures::pair()
    }

    #[test]
    fn converts_classic_examples() {
        let p = pair();
        assert_eq!(p.convert("ghbdsn", Lang::En).as_deref(), Some("привіт"));
        assert_eq!(p.convert("руддщ", Lang::Uk).as_deref(), Some("hello"));
        assert_eq!(p.convert("lj,hbq", Lang::En).as_deref(), Some("добрий"));
    }

    #[test]
    fn keeps_case_through_shift() {
        let p = pair();
        assert_eq!(p.convert("Ghbdsn", Lang::En).as_deref(), Some("Привіт"));
        assert_eq!(p.convert("РУДДЩ", Lang::Uk).as_deref(), Some("HELLO"));
    }

    #[test]
    fn round_trip() {
        let p = pair();
        for w in ["їжак", "м'ята", "щастя", "юність", "єдність"] {
            let en = p.convert(w, Lang::Uk).unwrap();
            assert_eq!(p.convert(&en, Lang::En).as_deref(), Some(w), "{w} -> {en}");
        }
    }

    #[test]
    fn unknown_chars_fail() {
        let p = pair();
        assert_eq!(p.convert("привіт€", Lang::Uk), None);
    }

    #[test]
    fn render_strokes() {
        let p = pair();
        let strokes: Vec<KeyStroke> = "ghbdsn"
            .chars()
            .map(|c| p.en.stroke_for(c).unwrap())
            .collect();
        assert_eq!(p.render(&strokes, Lang::Uk).as_deref(), Some("привіт"));
        assert_eq!(p.render(&strokes, Lang::En).as_deref(), Some("ghbdsn"));
    }
}
