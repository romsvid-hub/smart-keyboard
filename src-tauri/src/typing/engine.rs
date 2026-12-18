//! Word buffer and word boundaries: turns key presses into finished words
//! and asks the detector about each one.
//!
//! Pure logic with no OS calls, so it is tested with fixture layouts.
//! Privacy: the buffer holds only the word being typed. It is cleared at
//! every boundary, Reset and Break, and is never logged or saved.

use crate::detector::{self, Verdict};
use crate::layout::{KeyStroke, Lang, LayoutPair};

/// One key press, already decoded by the platform listener.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    /// A key that produced a character (no Cmd/Ctrl/Alt held).
    Text {
        stroke: KeyStroke,
        ch: char,
        /// Layout language if the OS tells it (Windows). None: infer from `ch`.
        lang: Option<Lang>,
    },
    Backspace,
    /// Enter or Tab: ends the word, but the text after it cannot be
    /// re-typed safely (Enter may have sent a chat message).
    Break,
    /// Caret moved or context changed: arrows, shortcuts, clicks, app switch.
    Reset,
}

/// A word that looks typed in the wrong layout.
#[derive(Debug, Clone, PartialEq)]
pub struct Hint {
    /// The word as it appears on screen ("ghbdsn").
    pub typed: String,
    /// What the user meant ("привіт").
    pub corrected: String,
    /// Characters to delete before the caret to remove the word and the
    /// boundary character after it.
    pub erase: usize,
    /// Text to type instead: corrected word plus the same boundary character.
    pub retype: String,
    /// False when the word ended with Enter/Tab: only copying is safe.
    pub fixable: bool,
}

#[derive(Debug, Clone, Copy)]
struct Key {
    stroke: KeyStroke,
    ch: char,
    lang: Option<Lang>,
    /// The character matches neither layout (a third layout, e.g. AltGr).
    foreign: bool,
}

pub struct Engine {
    pair: LayoutPair,
    word: Vec<Key>,
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | 'ʼ' | '`')
}

fn same_letter(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

impl Engine {
    pub fn new(pair: LayoutPair) -> Self {
        Self {
            pair,
            word: Vec::new(),
        }
    }

    /// Characters of the current unfinished word (for tests only).
    #[cfg(test)]
    fn current(&self) -> String {
        self.word.iter().map(|k| k.ch).collect()
    }

    /// Feeds one key press. Returns a hint when a finished word looks wrong.
    pub fn feed(&mut self, input: Input) -> Option<Hint> {
        self.feed_ex(input).0
    }

    /// Like `feed`, and also tells whether this key ended a word.
    pub fn feed_ex(&mut self, input: Input) -> (Option<Hint>, bool) {
        match input {
            Input::Backspace => {
                self.word.pop();
                (None, false)
            }
            Input::Reset => {
                self.word.clear();
                (None, false)
            }
            Input::Break => (self.finish(None), true),
            Input::Text { stroke, ch, lang } => {
                let key = self.decode(stroke, ch, lang);
                if self.is_word_key(&key) {
                    self.word.push(key);
                    (None, false)
                } else {
                    (self.finish(Some(ch)), true)
                }
            }
        }
    }

    fn decode(&self, stroke: KeyStroke, ch: char, lang: Option<Lang>) -> Key {
        let uk = self
            .pair
            .uk
            .char_for(stroke)
            .is_some_and(|c| same_letter(c, ch));
        let en = self
            .pair
            .en
            .char_for(stroke)
            .is_some_and(|c| same_letter(c, ch));
        let inferred = match (uk, en) {
            (true, false) => Some(Lang::Uk),
            (false, true) => Some(Lang::En),
            _ => None,
        };
        Key {
            stroke,
            ch,
            lang: lang.or(inferred),
            foreign: !uk && !en,
        }
    }

    /// Letters, apostrophes and digits in either layout belong to a word:
    /// "lj,hbq" is one word because "," is "б" in the Ukrainian layout.
    fn is_word_key(&self, key: &Key) -> bool {
        let word_char = |c: char| c.is_alphanumeric() || is_apostrophe(c);
        if word_char(key.ch) {
            return true;
        }
        [&self.pair.uk, &self.pair.en]
            .iter()
            .filter_map(|l| l.char_for(key.stroke))
            .any(|c| c.is_alphabetic() || is_apostrophe(c))
    }

    /// Ends the current word. `boundary` is the character that ended it,
    /// None for Enter/Tab.
    fn finish(&mut self, boundary: Option<char>) -> Option<Hint> {
        let word = std::mem::take(&mut self.word);
        if word.is_empty() || word.iter().any(|k| k.foreign) {
            return None;
        }
        // All keys must agree on the layout.
        let mut langs = word.iter().filter_map(|k| k.lang);
        let lang = langs.next()?;
        if langs.any(|l| l != lang) {
            return None;
        }

        let typed: String = word.iter().map(|k| k.ch).collect();
        let full = self.check(&word, lang);
        // "hello," : try again without trailing punctuation of this layout.
        let trailing = word
            .iter()
            .rev()
            .take_while(|k| !(k.ch.is_alphanumeric() || is_apostrophe(k.ch)))
            .count();
        let trimmed = (trailing > 0 && trailing < word.len())
            .then(|| self.check(&word[..word.len() - trailing], lang))
            .flatten();

        let corrected = match (full, trimmed) {
            (Some((c, true)), _) => c,
            (_, Some((c, _))) => {
                let tail: String = word[word.len() - trailing..].iter().map(|k| k.ch).collect();
                c + &tail
            }
            (Some((c, false)), None) => c,
            (None, None) => return None,
        };

        let mut retype = corrected.clone();
        if let Some(b) = boundary {
            retype.push(b);
        }
        Some(Hint {
            erase: typed.chars().count() + usize::from(boundary.is_some()),
            typed,
            corrected,
            retype,
            fixable: boundary.is_some(),
        })
    }

    /// Runs the detector on keys typed in `lang`. Returns the correction and
    /// whether it is a known word.
    fn check(&self, keys: &[Key], lang: Lang) -> Option<(String, bool)> {
        let typed: String = keys.iter().map(|k| k.ch).collect();
        let cur = self.pair.get(lang);
        let other = self.pair.get(lang.other());
        // Same keys in the other layout. Caps Lock flips letter case without
        // Shift, so copy the case difference over.
        let alt: Option<String> = keys
            .iter()
            .map(|k| {
                let o = other.char_for(k.stroke)?;
                let base = cur.char_for(k.stroke);
                let flipped = base.is_some_and(|b| b != k.ch && same_letter(b, k.ch));
                Some(if flipped { flip_case(o) } else { o })
            })
            .collect();
        match detector::check(&typed, lang, alt.as_deref()) {
            Verdict::Wrong {
                corrected, known, ..
            } => Some((corrected, known)),
            Verdict::Keep => None,
        }
    }
}

fn flip_case(c: char) -> char {
    if c.is_uppercase() {
        c.to_lowercase().next().unwrap_or(c)
    } else {
        c.to_uppercase().next().unwrap_or(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::fixtures;

    /// Types `text` in `lang` the way the listener reports it.
    fn type_text(e: &mut Engine, text: &str, lang: Lang, tell_lang: bool) -> Vec<Hint> {
        let pair = fixtures::pair();
        let layout = pair.get(lang);
        let mut hints = vec![];
        for ch in text.chars() {
            let input = match ch {
                '\n' => Input::Break,
                '\u{8}' => Input::Backspace,
                _ => {
                    let stroke = layout
                        .stroke_for(ch)
                        .or_else(|| {
                            (ch == ' ').then_some(KeyStroke {
                                code: 999,
                                shift: false,
                            })
                        })
                        .expect("char on layout");
                    Input::Text {
                        stroke,
                        ch,
                        lang: tell_lang.then_some(lang),
                    }
                }
            };
            hints.extend(e.feed(input));
        }
        hints
    }

    fn engine() -> Engine {
        Engine::new(fixtures::pair())
    }

    #[test]
    fn flags_word_at_space() {
        let mut e = engine();
        let h = type_text(&mut e, "ghbdsn ", Lang::En, false);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].typed, "ghbdsn");
        assert_eq!(h[0].corrected, "привіт");
        assert_eq!(h[0].erase, 7);
        assert_eq!(h[0].retype, "привіт ");
        assert!(h[0].fixable);
        assert_eq!(e.current(), "", "buffer cleared at the boundary");
    }

    #[test]
    fn punctuation_keys_inside_word() {
        let mut e = engine();
        let h = type_text(&mut e, "lj,hbq ", Lang::En, false);
        assert_eq!(h[0].corrected, "добрий");
        let h = type_text(&mut e, "lzre. ", Lang::En, false);
        assert_eq!(h[0].corrected, "дякую");
    }

    #[test]
    fn english_in_ukrainian_layout() {
        let mut e = engine();
        let h = type_text(&mut e, "руддщ ", Lang::Uk, true);
        assert_eq!(h[0].corrected, "hello");
    }

    #[test]
    fn correct_sentence_gives_no_hints() {
        let mut e = engine();
        assert!(type_text(&mut e, "hello, world. this is fine! ", Lang::En, false).is_empty());
        assert!(type_text(&mut e, "привіт, як справи? все добре. ", Lang::Uk, false).is_empty());
    }

    #[test]
    fn several_words_each_checked() {
        let mut e = engine();
        let h = type_text(&mut e, "ghbdsn zr cghfdb ", Lang::En, false);
        let got: Vec<_> = h.iter().map(|h| h.corrected.as_str()).collect();
        assert_eq!(got, ["привіт", "справи"]);
    }

    #[test]
    fn trailing_comma_is_kept_outside_the_word() {
        let mut e = engine();
        // "hello," typed correctly: the comma is "б" in Ukrainian, but
        // "hello" alone is a real word.
        assert!(type_text(&mut e, "hello, ", Lang::En, false).is_empty());
    }

    #[test]
    fn backspace_edits_the_word() {
        let mut e = engine();
        let h = type_text(&mut e, "ghbdx\u{8}sn ", Lang::En, false);
        assert_eq!(h[0].corrected, "привіт");
    }

    #[test]
    fn reset_drops_the_word() {
        let mut e = engine();
        type_text(&mut e, "ghbd", Lang::En, false);
        e.feed(Input::Reset);
        assert!(type_text(&mut e, "sn ", Lang::En, false).is_empty());
    }

    #[test]
    fn enter_gives_copy_only_hint() {
        let mut e = engine();
        let h = type_text(&mut e, "ghbdsn\n", Lang::En, false);
        assert_eq!(h[0].corrected, "привіт");
        assert!(!h[0].fixable);
        assert_eq!(h[0].retype, "привіт");
        assert_eq!(h[0].erase, 6);
    }

    #[test]
    fn digits_make_the_word_protected() {
        let mut e = engine();
        assert!(type_text(&mut e, "ghbdsn2 ", Lang::En, false).is_empty());
    }

    #[test]
    fn mixed_layouts_in_one_word_are_skipped() {
        let mut e = engine();
        type_text(&mut e, "ghb", Lang::En, true);
        assert!(type_text(&mut e, "віт ", Lang::Uk, true).is_empty());
    }

    #[test]
    fn foreign_characters_are_skipped() {
        let mut e = engine();
        let stroke = fixtures::pair().en.stroke_for('g').unwrap();
        e.feed(Input::Text {
            stroke,
            ch: 'ы',
            lang: None,
        });
        assert!(type_text(&mut e, "hbdsn ", Lang::En, false).is_empty());
    }

    #[test]
    fn caps_lock_keeps_case() {
        let mut e = engine();
        // Caps Lock: uppercase letters without Shift in the stroke.
        let en = fixtures::pair().en;
        for c in "ghbdsn".chars() {
            let stroke = en.stroke_for(c).unwrap();
            e.feed(Input::Text {
                stroke,
                ch: c.to_ascii_uppercase(),
                lang: None,
            });
        }
        let h = e.feed(Input::Text {
            stroke: KeyStroke {
                code: 999,
                shift: false,
            },
            ch: ' ',
            lang: None,
        });
        assert_eq!(h.unwrap().corrected, "ПРИВІТ");
    }

    #[test]
    fn hyphen_splits_words() {
        let mut e = engine();
        let h = type_text(&mut e, "ghbdsn-ghbdsn ", Lang::En, false);
        assert_eq!(h.len(), 2);
    }
}
