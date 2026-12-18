//! Letter-trigram language model plus a list of frequent words.
//! Built by scripts/build-models.mjs from CC0 / public-domain text.

use std::collections::{HashMap, HashSet};

/// Word boundary marker used in the model files.
const BOUNDARY: char = '_';
/// Add-k smoothing for unseen trigrams.
const SMOOTHING: f64 = 0.1;

pub struct LangModel {
    alphabet: HashSet<char>,
    trigrams: HashMap<[char; 3], u32>,
    contexts: HashMap<[char; 2], u32>,
    words: HashSet<String>,
    vocab: f64,
}

impl LangModel {
    /// Parses the text format written by build-models.mjs.
    pub fn parse(text: &str) -> Self {
        let mut alphabet = HashSet::new();
        let mut trigrams = HashMap::new();
        let mut contexts: HashMap<[char; 2], u32> = HashMap::new();
        let mut words = HashSet::new();
        for line in text.lines() {
            let mut parts = line.split(' ');
            match parts.next() {
                Some("alphabet") => alphabet.extend(parts.next().unwrap_or("").chars()),
                Some("t") => {
                    let (Some(t), Some(Ok(n))) =
                        (parts.next(), parts.next().map(str::parse::<u32>))
                    else {
                        continue;
                    };
                    let c: Vec<char> = t.chars().collect();
                    if c.len() == 3 {
                        trigrams.insert([c[0], c[1], c[2]], n);
                        *contexts.entry([c[0], c[1]]).or_default() += n;
                    }
                }
                Some("w") => {
                    if let Some(w) = parts.next() {
                        words.insert(w.to_string());
                    }
                }
                _ => {}
            }
        }
        // Letters + apostrophe + boundary.
        let vocab = (alphabet.len() + 1) as f64;
        Self {
            alphabet,
            trigrams,
            contexts,
            words,
            vocab,
        }
    }

    /// True if every character belongs to this language's alphabet.
    pub fn is_valid(&self, word: &str) -> bool {
        !word.is_empty() && word.chars().all(|c| self.alphabet.contains(&c))
    }

    pub fn is_known(&self, word: &str) -> bool {
        self.words.contains(word)
    }

    /// Average log-probability per character (higher is more plausible).
    /// The word must be lowercase and valid for this language.
    pub fn score(&self, word: &str) -> f64 {
        let chars: Vec<char> = [BOUNDARY, BOUNDARY]
            .into_iter()
            .chain(word.chars())
            .chain(std::iter::once(BOUNDARY))
            .collect();
        let mut total = 0.0;
        for w in chars.windows(3) {
            let tri = self.trigrams.get(&[w[0], w[1], w[2]]).copied().unwrap_or(0) as f64;
            let ctx = self.contexts.get(&[w[0], w[1]]).copied().unwrap_or(0) as f64;
            total += ((tri + SMOOTHING) / (ctx + SMOOTHING * self.vocab)).ln();
        }
        total / (chars.len() - 2) as f64
    }
}
