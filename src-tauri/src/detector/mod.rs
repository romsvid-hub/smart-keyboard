//! Decides whether a word was typed in the wrong keyboard layout.
//!
//! Pure logic, no I/O: the caller passes the word as typed and the same
//! keys read in the other layout (see `layout::LayoutPair::convert`).
//! Thresholds are conservative: a missed hint costs little, a false hint
//! on a correct word annoys. See docs/TESTING.md for measured accuracy.

mod model;

use std::sync::LazyLock;

use crate::layout::Lang;
use model::LangModel;

static UK: LazyLock<LangModel> =
    LazyLock::new(|| LangModel::parse(include_str!("../../../data/models/uk.txt")));
static EN: LazyLock<LangModel> =
    LazyLock::new(|| LangModel::parse(include_str!("../../../data/models/en.txt")));

/// Words shorter than this (in characters / keys) are never flagged.
pub const MIN_LETTERS: usize = 3;
/// How much more plausible (avg log-prob per char) the other variant must
/// be when it is a known word.
const MARGIN_KNOWN: f64 = 0.7;
/// Same, when the other variant is not in the word list.
const MARGIN_UNKNOWN: f64 = 2.0;
/// The other variant must also look like a real word on its own.
const MIN_ALT_SCORE: f64 = -3.2;
/// Looser bar when the typed text cannot be a word at all ("lj,hbq":
/// punctuation inside a word that maps to letters in the other layout).
const MIN_ALT_SCORE_INVALID: f64 = -3.9;
/// Score given to text that has characters outside the language alphabet.
const INVALID_SCORE: f64 = -8.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Leave the word alone.
    Keep,
    /// The word was most likely typed in the wrong layout.
    Wrong {
        corrected: String,
        lang: Lang,
        /// Score difference between the variants, for logging-free tuning.
        margin: f64,
        /// The corrected word is in the frequent-word list.
        known: bool,
    },
}

fn model(lang: Lang) -> &'static LangModel {
    match lang {
        Lang::Uk => &UK,
        Lang::En => &EN,
    }
}

/// Lowercase with apostrophe variants unified, as in the model files.
fn normalize(word: &str) -> String {
    word.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '’' | 'ʼ' | '‘' | '`' => '\'',
            c => c,
        })
        .collect()
}

fn letter_count(word: &str) -> usize {
    word.chars().filter(|c| c.is_alphabetic()).count()
}

/// Tokens that must never be touched, whatever the models say.
fn is_protected(typed: &str) -> bool {
    // Short tokens. Counted in characters, not letters: "d;t" is 3 keys
    // that read as "вже" in the Ukrainian layout.
    if typed.chars().count() < MIN_LETTERS {
        return true;
    }
    // Numbers and words with digits: "2024", "mp3", "covid19".
    if typed.chars().any(|c| c.is_ascii_digit()) {
        return true;
    }
    // URLs, emails, paths, hashtags, mentions.
    if typed.contains("://")
        || typed.contains('@')
        || typed.contains('#')
        || typed.starts_with("www.")
    {
        return true;
    }
    // Mixed scripts within the typed word itself: "Wi-Fiмережа".
    let latin = typed.chars().any(|c| c.is_ascii_alphabetic());
    let cyrillic = typed
        .chars()
        .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    if latin && cyrillic {
        return true;
    }
    // camelCase / PascalCase / iPhone: an uppercase letter after a lowercase one.
    let chars: Vec<char> = typed.chars().filter(|c| c.is_alphabetic()).collect();
    chars
        .windows(2)
        .any(|w| w[0].is_lowercase() && w[1].is_uppercase())
}

/// Copies the capitalization of `typed` onto `alt` when the layouts disagree
/// about case (they do not for letters, but do for keys like `,` ↔ `б`).
fn match_case(typed: &str, alt: &str) -> String {
    let typed_letters: Vec<char> = typed.chars().filter(|c| c.is_alphabetic()).collect();
    let all_upper = typed_letters.len() > 1 && typed_letters.iter().all(|c| c.is_uppercase());
    if all_upper {
        return alt.chars().flat_map(char::to_uppercase).collect();
    }
    alt.to_string()
}

/// Checks one word.
///
/// * `typed` - the word as it appeared on screen.
/// * `typed_lang` - language of the layout it was typed in.
/// * `alt` - the same keys read in the other layout, if every key maps.
pub fn check(typed: &str, typed_lang: Lang, alt: Option<&str>) -> Verdict {
    let Some(alt) = alt else { return Verdict::Keep };
    if is_protected(typed) {
        return Verdict::Keep;
    }
    let alt_lang = typed_lang.other();
    let (cur, other) = (model(typed_lang), model(alt_lang));
    let typed_n = normalize(typed);
    let alt_n = normalize(alt);

    // The other variant must be a clean word: letters, inner apostrophes.
    if !other.is_valid(&alt_n)
        || alt_n.starts_with('\'')
        || alt_n.ends_with('\'')
        || letter_count(&alt_n) < MIN_LETTERS
    {
        return Verdict::Keep;
    }
    // A real word in the current language is never flagged.
    if cur.is_known(&typed_n) {
        return Verdict::Keep;
    }

    let typed_valid = cur.is_valid(&typed_n);
    let typed_score = if typed_valid {
        cur.score(&typed_n)
    } else {
        INVALID_SCORE
    };
    let min_alt = if typed_valid {
        MIN_ALT_SCORE
    } else {
        MIN_ALT_SCORE_INVALID
    };
    let alt_score = other.score(&alt_n);
    let margin = alt_score - typed_score;
    let alt_known = other.is_known(&alt_n);

    let wrong = if alt_known {
        margin >= MARGIN_KNOWN
    } else {
        margin >= MARGIN_UNKNOWN && alt_score >= min_alt
    };
    if wrong {
        Verdict::Wrong {
            corrected: match_case(typed, alt),
            lang: alt_lang,
            margin,
            known: alt_known,
        }
    } else {
        Verdict::Keep
    }
}

/// How plausible a word is in `lang` (average log-probability per
/// character) and whether it is a known word. Punctuation around the word
/// is ignored. None when nothing is left. Used to judge whole phrases.
pub fn word_score(word: &str, lang: Lang) -> Option<(f64, bool)> {
    let n = normalize(word);
    let core = n.trim_matches(|c: char| !(c.is_alphanumeric() || c == '\''));
    if core.is_empty() {
        return None;
    }
    let m = model(lang);
    let score = if m.is_valid(core) {
        m.score(core)
    } else {
        INVALID_SCORE
    };
    Some((score, m.is_known(core)))
}

/// Loads both models now instead of on the first word.
pub fn warm_up() {
    LazyLock::force(&UK);
    LazyLock::force(&EN);
}

#[cfg(test)]
mod tests;
