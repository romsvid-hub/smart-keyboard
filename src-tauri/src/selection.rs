//! Selected text typed in the wrong layout: finds it and converts it.
//!
//! Pure logic with no OS calls, tested with fixture layouts.
//!
//! Rules (docs/CONCEPT.md, 3.4):
//! * a word is wrong when the detector says so (the same check as live typing);
//! * if most words of one script are wrong, the whole run of that script is
//!   converted, short words too ("ghbdsn z nen" → "привіт я тут");
//! * otherwise only the wrong words are converted;
//! * `force` (the hotkey) converts the dominant script even when the detector
//!   is unsure.

use crate::detector::{self, Verdict};
use crate::layout::{Lang, LayoutPair};

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | 'ʼ' | '`')
}

fn is_cyrillic(c: char) -> bool {
    matches!(c, '\u{0400}'..='\u{04FF}')
}

/// Layout a token was typed in, judged by its letters. None for tokens with
/// no letters or with letters of both scripts.
fn script(token: &str) -> Option<Lang> {
    let latin = token.chars().any(|c| c.is_ascii_alphabetic());
    let cyrillic = token.chars().any(is_cyrillic);
    match (latin, cyrillic) {
        (true, false) => Some(Lang::En),
        (false, true) => Some(Lang::Uk),
        _ => None,
    }
}

/// The layout a word was typed in, judged by its letters.
pub fn script_of(text: &str) -> Option<Lang> {
    script(text)
}

/// Converts every token typed in `from` to the other layout and keeps the
/// rest: the short words between two wrong words of one phrase.
pub fn convert_words(text: &str, from: Lang, pair: &LayoutPair) -> String {
    tokens(text)
        .into_iter()
        .map(|t| {
            if script(t) == Some(from) {
                pair.convert(t, from).unwrap_or_else(|| t.to_string())
            } else {
                t.to_string()
            }
        })
        .collect()
}

/// Splits text into runs of whitespace and non-whitespace, keeping both.
fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev_ws: Option<bool> = None;
    for (i, c) in text.char_indices() {
        let ws = c.is_whitespace();
        if prev_ws.is_some_and(|p| p != ws) {
            out.push(&text[start..i]);
            start = i;
        }
        prev_ws = Some(ws);
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// The detector's correction of one token, or None to keep it.
/// Mirrors live typing: "ghbdsn," is checked whole, then without the
/// trailing punctuation.
fn check_token(token: &str, lang: Lang, pair: &LayoutPair) -> Option<String> {
    let verdict = |t: &str| detector::check(t, lang, pair.convert(t, lang).as_deref());
    let full = verdict(token);
    if let Verdict::Wrong {
        corrected,
        known: true,
        ..
    } = &full
    {
        return Some(corrected.clone());
    }
    let core = token.trim_end_matches(|c: char| !(c.is_alphanumeric() || is_apostrophe(c)));
    if !core.is_empty() && core.len() < token.len() {
        if let Verdict::Wrong { corrected, .. } = verdict(core) {
            return Some(corrected + &token[core.len()..]);
        }
    }
    match full {
        Verdict::Wrong { corrected, .. } => Some(corrected),
        Verdict::Keep => None,
    }
}

/// Minimum letters in a run before the phrase check is trusted.
const PHRASE_MIN_CHARS: usize = 8;
/// How much more plausible, per character, the converted phrase must be.
const PHRASE_MARGIN: f64 = 1.0;

/// Judges all tokens of one script together: short words that are never
/// flagged alone ("z", "yf") still count here. True when the same keys in
/// the other layout read clearly better as a whole.
fn phrase_wrong(parts: &[&str], scripts: &[Option<Lang>], lang: Lang, pair: &LayoutPair) -> bool {
    let (mut typed_sum, mut alt_sum, mut chars) = (0.0, 0.0, 0usize);
    let (mut typed_known, mut alt_known) = (0usize, 0usize);
    for (part, s) in parts.iter().zip(scripts) {
        if *s != Some(lang) {
            continue;
        }
        let Some(alt) = pair.convert(part, lang) else {
            continue;
        };
        let (Some((ts, tk)), Some((as_, ak))) = (
            detector::word_score(part, lang),
            detector::word_score(&alt, lang.other()),
        ) else {
            continue;
        };
        let n = part.chars().count();
        typed_sum += ts * n as f64;
        alt_sum += as_ * n as f64;
        chars += n;
        typed_known += usize::from(tk);
        alt_known += usize::from(ak);
    }
    chars >= PHRASE_MIN_CHARS
        && (alt_sum - typed_sum) / chars as f64 >= PHRASE_MARGIN
        && alt_known > typed_known
}

/// The corrected text, or None when nothing should change.
pub fn fix(text: &str, pair: &LayoutPair, force: bool) -> Option<String> {
    let parts = tokens(text);
    let scripts: Vec<Option<Lang>> = parts.iter().map(|t| script(t)).collect();
    let checks: Vec<Option<String>> = parts
        .iter()
        .zip(&scripts)
        .map(|(t, s)| s.and_then(|lang| check_token(t, lang, pair)))
        .collect();

    let count = |lang: Lang, wrong_only: bool| {
        scripts
            .iter()
            .zip(&checks)
            .filter(|(s, c)| **s == Some(lang) && (!wrong_only || c.is_some()))
            .count()
    };
    let (wrong_uk, wrong_en) = (count(Lang::Uk, true), count(Lang::En, true));
    let (all_uk, all_en) = (count(Lang::Uk, false), count(Lang::En, false));

    // The script the mistakes were typed in.
    let (dominant, wrong, all) = if wrong_uk + wrong_en > 0 {
        if wrong_en >= wrong_uk {
            (Lang::En, wrong_en, all_en)
        } else {
            (Lang::Uk, wrong_uk, all_uk)
        }
    } else if phrase_wrong(&parts, &scripts, Lang::En, pair) {
        (Lang::En, all_en, all_en)
    } else if phrase_wrong(&parts, &scripts, Lang::Uk, pair) {
        (Lang::Uk, all_uk, all_uk)
    } else if force && all_uk + all_en > 0 {
        if all_en >= all_uk {
            (Lang::En, 0, all_en)
        } else {
            (Lang::Uk, 0, all_uk)
        }
    } else {
        return None;
    };
    let convert_all = force || wrong * 2 >= all || phrase_wrong(&parts, &scripts, dominant, pair);

    let mut out = String::with_capacity(text.len());
    for ((part, s), check) in parts.iter().zip(&scripts).zip(&checks) {
        let replacement = if *s != Some(dominant) {
            None
        } else if let Some(c) = check {
            Some(c.clone())
        } else if convert_all {
            pair.convert(part, dominant)
        } else {
            None
        };
        out.push_str(replacement.as_deref().unwrap_or(part));
    }
    (out != text).then_some(out)
}

/// Shortens long text for the hint: "ghbdsn rfr cghfdb gjxtve…".
pub fn preview(text: &str, max: usize) -> String {
    let one_line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= max {
        return one_line;
    }
    let cut: String = one_line.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::fixtures::pair;

    fn fixed(text: &str) -> Option<String> {
        fix(text, &pair(), false)
    }

    #[test]
    fn whole_sentence_in_wrong_layout() {
        assert_eq!(fixed("ghbdsn yf dct").as_deref(), Some("привіт на все"));
        assert_eq!(fixed("руддщ цщкдв").as_deref(), Some("hello world"));
    }

    #[test]
    fn short_words_follow_the_sentence() {
        assert_eq!(fixed("ghbdsn z nen").as_deref(), Some("привіт я тут"));
    }

    #[test]
    fn one_wrong_word_in_a_correct_sentence() {
        assert_eq!(
            fixed("Привіт, ghbdsn усім").as_deref(),
            Some("Привіт, привіт усім")
        );
        assert_eq!(
            fixed("hello world and ghbdsn").as_deref(),
            Some("hello world and привіт")
        );
    }

    #[test]
    fn correct_text_is_left_alone() {
        assert_eq!(fixed("привіт як справи"), None);
        assert_eq!(fixed("hello how are you"), None);
        assert_eq!(fixed("https://example.com 2026"), None);
        assert_eq!(fixed("   "), None);
    }

    #[test]
    fn whitespace_and_line_breaks_are_kept() {
        assert_eq!(fixed("ghbdsn\n  cdsn").as_deref(), Some("привіт\n  світ"));
    }

    #[test]
    fn trailing_punctuation_is_kept() {
        assert_eq!(fixed("ghbdsn!").as_deref(), Some("привіт!"));
    }

    #[test]
    fn force_converts_even_unsure_text() {
        assert_eq!(fixed("nb"), None);
        assert_eq!(fix("nb", &pair(), true).as_deref(), Some("ти"));
        assert_eq!(fix("123", &pair(), true), None);
    }

    #[test]
    fn judges_whole_sentences() {
        // Each word alone is too short or too unsure to be flagged.
        assert_eq!(fixed("z nen s nb nfv").as_deref(), Some("я тут і ти там"));
        assert_eq!(
            fixed("Ghbdsn, zr cghfdb? Dct lj,ht").as_deref(),
            Some("Привіт, як справи? Все добре")
        );
        assert_eq!(
            fixed("руддщ, рщц фку нщг").as_deref(),
            Some("hello, how are you")
        );
        // Real sentences stay as they are.
        assert_eq!(fixed("so it is in the box"), None);
        assert_eq!(fixed("я тут і ти там"), None);
        assert_eq!(fixed("ok, see you at 5"), None);
    }

    #[test]
    fn converts_words_of_one_script() {
        assert_eq!(convert_words("z ", Lang::En, &pair()), "я ");
        assert_eq!(
            convert_words("z 42 привіт ", Lang::En, &pair()),
            "я 42 привіт "
        );
    }

    #[test]
    fn preview_shortens_and_flattens() {
        assert_eq!(preview("ab\ncd", 10), "ab cd");
        assert_eq!(preview("abcdef ghij", 6), "abcdef…");
    }
}
