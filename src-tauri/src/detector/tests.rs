use super::*;
use crate::layout::{fixtures, LayoutPair};

fn pair() -> LayoutPair {
    fixtures::pair()
}

/// Runs the detector the way the live listener will: `typed` in `lang`,
/// alternative computed through the layout tables.
fn run(p: &LayoutPair, typed: &str, lang: Lang) -> Verdict {
    let alt = p.convert(typed, lang);
    check(typed, lang, alt.as_deref())
}

fn eval_words(lang: Lang) -> Vec<&'static str> {
    let text = match lang {
        Lang::Uk => include_str!("../../../data/eval/uk.txt"),
        Lang::En => include_str!("../../../data/eval/en.txt"),
    };
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

fn debug_margin(typed: &str, lang: Lang) -> String {
    let p = pair();
    let Some(alt) = p.convert(typed, lang) else {
        return "-".into();
    };
    let (t, a) = (normalize(typed), normalize(&alt));
    let ts = if model(lang).is_valid(&t) {
        model(lang).score(&t)
    } else {
        INVALID_SCORE
    };
    let as_ = model(lang.other()).score(&a);
    format!(
        "t={ts:.2} a={as_:.2} known={} cur_known={}",
        model(lang.other()).is_known(&a),
        model(lang).is_known(&t)
    )
}

struct Stats {
    total: usize,
    false_positives: Vec<String>,
    wrong_total: usize,
    missed: Vec<String>,
    miscorrected: Vec<String>,
}

fn evaluate(lang: Lang) -> Stats {
    let p = pair();
    let mut s = Stats {
        total: 0,
        false_positives: vec![],
        wrong_total: 0,
        missed: vec![],
        miscorrected: vec![],
    };
    for word in eval_words(lang) {
        // Typed correctly: must be left alone.
        s.total += 1;
        if let Verdict::Wrong { corrected, .. } = run(&p, word, lang) {
            s.false_positives.push(format!("{word} -> {corrected}"));
        }
        // Typed in the wrong layout: should be caught and restored.
        let Some(garbled) = p.convert(word, lang) else {
            continue;
        };
        s.wrong_total += 1;
        match run(&p, &garbled, lang.other()) {
            Verdict::Keep => s.missed.push(format!(
                "{garbled} ({word}) {}",
                debug_margin(&garbled, lang.other())
            )),
            Verdict::Wrong { corrected, .. } if corrected != word => s
                .miscorrected
                .push(format!("{garbled} -> {corrected} ({word})")),
            _ => {}
        }
    }
    s
}

fn report(lang: Lang, s: &Stats) -> (f64, f64) {
    let fp = s.false_positives.len() as f64 / s.total as f64 * 100.0;
    let recall = (s.wrong_total - s.missed.len()) as f64 / s.wrong_total as f64 * 100.0;
    eprintln!(
        "[{lang:?}] correct words: {} , false hints: {} ({fp:.2}%) | wrong-layout words: {} , caught: {recall:.1}% , miscorrected: {}",
        s.total,
        s.false_positives.len(),
        s.wrong_total,
        s.miscorrected.len()
    );
    eprintln!("  false hints: {:?}", s.false_positives);
    eprintln!(
        "  missed (first 40): {:?}",
        s.missed.iter().take(40).collect::<Vec<_>>()
    );
    eprintln!("  miscorrected: {:?}", s.miscorrected);
    (fp, recall)
}

/// Accuracy on held-out sentences (never used for training).
/// `cargo test detector::tests::held_out -- --nocapture` prints the report.
#[test]
fn held_out() {
    for lang in [Lang::Uk, Lang::En] {
        let s = evaluate(lang);
        let (fp, recall) = report(lang, &s);
        assert!(
            fp <= 0.3,
            "{lang:?}: false hint rate {fp:.2}% is above 0.3%"
        );
        assert!(
            recall >= 90.0,
            "{lang:?}: caught only {recall:.1}% of wrong-layout words"
        );
        assert!(
            s.miscorrected.is_empty(),
            "{lang:?}: miscorrected {:?}",
            s.miscorrected
        );
    }
}

// ---------------------------------------------------------------------------
// Hand-written cases. Each list item is one test case (see `cases_count`).
// ---------------------------------------------------------------------------

/// Ukrainian words, typed by mistake with the English layout on.
const UK_WORDS: &[&str] = &[
    // everyday
    "привіт",
    "дякую",
    "будь",
    "ласка",
    "добрий",
    "ранок",
    "вечір",
    "день",
    "добре",
    "звичайно",
    "сьогодні",
    "завтра",
    "вчора",
    "тиждень",
    "місяць",
    "година",
    "хвилина",
    "зараз",
    "потім",
    "можна",
    "треба",
    "хочу",
    "знаю",
    "думаю",
    "бачу",
    "люблю",
    "кажу",
    "пишу",
    "читаю",
    "роблю",
    "людина",
    "люди",
    "дитина",
    "мама",
    "тато",
    "брат",
    "сестра",
    "друг",
    "подруга",
    "сім'я",
    "вода",
    "хліб",
    "кава",
    "чай",
    "молоко",
    "місто",
    "вулиця",
    "будинок",
    "кімната",
    "вікно",
    "дуже",
    "також",
    "тому",
    "якщо",
    "коли",
    "чому",
    "який",
    "яка",
    "інший",
    "кожен",
    "питання",
    "відповідь",
    "приклад",
    "правда",
    "робота",
    "грошей",
    "зустріч",
    "розмова",
    "новини",
    "країна",
    // work and tech
    "комп'ютер",
    "клавіатура",
    "розкладка",
    "програма",
    "налаштування",
    "повідомлення",
    "лист",
    "пошта",
    "телефон",
    "мережа",
    "сторінка",
    "посилання",
    "файл",
    "папка",
    "документ",
    "проєкт",
    "завдання",
    "дизайн",
    "макет",
    "кнопка",
    "екран",
    "помилка",
    "версія",
    "оновлення",
    "користувач",
    "пароль",
    // longer forms
    "українська",
    "незалежність",
    "відповідальність",
    "інформація",
    "можливість",
    "університет",
    "подивитися",
    "зрозуміло",
    "обов'язково",
    "п'ятниця",
    "м'ясо",
    "пам'ять",
    "з'їсти",
    // letters on punctuation keys: б ю ж є х ї
    "жовтий",
    "європа",
    "юнак",
    "хмара",
    "їжак",
    "бажаю",
    "люблю",
    "ніж",
    "стіл",
    "пісня",
];

/// English words, typed by mistake with the Ukrainian layout on.
const EN_WORDS: &[&str] = &[
    // everyday
    "hello",
    "thanks",
    "please",
    "morning",
    "evening",
    "today",
    "tomorrow",
    "yesterday",
    "week",
    "month",
    "people",
    "children",
    "mother",
    "father",
    "brother",
    "sister",
    "friend",
    "family",
    "water",
    "coffee",
    "house",
    "street",
    "window",
    "door",
    "table",
    "chair",
    "book",
    "letter",
    "phone",
    "number",
    "think",
    "know",
    "want",
    "need",
    "love",
    "like",
    "make",
    "take",
    "give",
    "write",
    "about",
    "would",
    "could",
    "should",
    "there",
    "their",
    "where",
    "which",
    "because",
    "before",
    "after",
    "again",
    "always",
    "never",
    "something",
    "nothing",
    "everything",
    "really",
    "maybe",
    "probably",
    "question",
    "answer",
    "example",
    "problem",
    "great",
    "little",
    "small",
    "large",
    "beautiful",
    "important",
    // work and tech
    "meeting",
    "project",
    "design",
    "computer",
    "keyboard",
    "layout",
    "program",
    "settings",
    "message",
    "email",
    "page",
    "link",
    "file",
    "folder",
    "document",
    "task",
    "button",
    "screen",
    "error",
    "version",
    "update",
    "user",
    "password",
    "release",
    "review",
    "feature",
    "deadline",
    "manager",
    "account",
    "money",
    // apostrophes and keys that become Ukrainian letters
    "don't",
    "can't",
    "it's",
    "you're",
    "world",
    "word",
    "order",
    "office",
    "travel",
    "quiet",
];

/// Correct Ukrainian text, typed with the Ukrainian layout: never flagged.
const UK_KEEP: &[&str] = &[
    "привіт",
    "дякую",
    "клавіатура",
    "розкладка",
    "налаштування",
    "повідомлення",
    "Київ",
    "Україна",
    "Львів",
    "Харків",
    "Одеса",
    "Дніпро",
    "Свідерський",
    "Шевченко",
    "Леся",
    "Франко",
    "смартфон",
    "ноутбук",
    "інтернет",
    "вебсайт",
    "застосунок",
    "стартап",
    "дедлайн",
    "мітинг",
    "фідбек",
    "лайк",
    "чат",
    "бот",
    "гугл",
    "фігма",
    "ютуб",
    "телеграм",
    "айфон",
    "макбук",
    "вайфай",
    "блютуз",
    "ого",
    "ага",
    "угу",
    "ммм",
    "ахах",
    "хаха",
    "лол",
    "кек",
    "окей",
    "ну",
    "руку",
    "рук",
    "пару",
    "тут",
    "нас",
    "вас",
    "раз",
    "мене",
    "тебе",
    "себе",
    "ЗСУ",
    "НБУ",
    "ДСНС",
    "УВАГА",
    "ПРИВІТ",
    "Привіт",
    "м'ята",
    "п'ять",
    "сім'я",
    "об'єкт",
];

/// Correct English and technical text, typed with the English layout: never flagged.
const EN_KEEP: &[&str] = &[
    "hello",
    "world",
    "meeting",
    "keyboard",
    "layout",
    "deadline",
    "feedback",
    "London",
    "Kyiv",
    "Roman",
    "github",
    "gitlab",
    "kubernetes",
    "docker",
    "svelte",
    "tauri",
    "figma",
    "vercel",
    "npm",
    "pnpm",
    "json",
    "yaml",
    "toml",
    "localhost",
    "async",
    "await",
    "const",
    "println",
    "struct",
    "impl",
    "README",
    "TODO",
    "FIXME",
    "API",
    "URL",
    "HTTP",
    "CSS",
    "HTML",
    "SQL",
    "UX",
    "lol",
    "btw",
    "asap",
    "hmm",
    "omg",
    "wtf",
    "brb",
    "gonna",
    "wanna",
    "okay",
    "iPhone",
    "macOS",
    "iOS",
    "JavaScript",
    "TypeScript",
    "GitHub",
    "YouTube",
    "LinkedIn",
    "PayPal",
    "OpenAI",
    "Zelensky",
    "Shevchenko",
    "Kharkiv",
    "Lviv",
    "Dnipro",
    "Odesa",
    "borscht",
    "varenyky",
    "hryvnia",
    "pysanka",
];

/// Tokens that are never checked at all, in either layout.
const PROTECTED: &[(&str, Lang)] = &[
    // short: 1-2 keys
    ("rf", Lang::En),
    ("ns", Lang::En),
    ("z", Lang::En),
    ("ок", Lang::Uk),
    ("шт", Lang::Uk),
    ("я", Lang::Uk),
    // numbers and digits
    ("2024", Lang::En),
    ("12345", Lang::Uk),
    ("mp3", Lang::En),
    ("covid19", Lang::En),
    ("ghbdsn2", Lang::En),
    ("руддщ1", Lang::Uk),
    // urls, emails, mentions, hashtags
    ("https://ghbdsn.com", Lang::En),
    ("www.ghbdsn.com", Lang::En),
    ("ghbdsn@gmail.com", Lang::En),
    ("@ghbdsn", Lang::En),
    ("#ghbdsn", Lang::En),
    ("ftp://руддщ", Lang::Uk),
    // camelCase and mixed case
    ("getElementById", Lang::En),
    ("ghbDsn", Lang::En),
    ("useState", Lang::En),
    ("руддЩ", Lang::Uk),
    // mixed scripts
    ("Wi-Fiмережа", Lang::Uk),
    ("ghbвіт", Lang::En),
];

#[test]
fn wrong_layout_ukrainian_words_are_caught() {
    let p = pair();
    let mut failed = vec![];
    for &word in UK_WORDS {
        let garbled = p.convert(word, Lang::Uk).expect(word);
        match run(&p, &garbled, Lang::En) {
            Verdict::Wrong {
                corrected,
                lang: Lang::Uk,
                ..
            } if corrected == word => {}
            other => failed.push(format!(
                "{garbled} ({word}): {other:?} {}",
                debug_margin(&garbled, Lang::En)
            )),
        }
    }
    assert!(
        failed.is_empty(),
        "{} missed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

#[test]
fn wrong_layout_english_words_are_caught() {
    let p = pair();
    let mut failed = vec![];
    for &word in EN_WORDS {
        let garbled = p.convert(word, Lang::En).expect(word);
        match run(&p, &garbled, Lang::Uk) {
            Verdict::Wrong {
                corrected,
                lang: Lang::En,
                ..
            } if corrected == word => {}
            other => failed.push(format!(
                "{garbled} ({word}): {other:?} {}",
                debug_margin(&garbled, Lang::Uk)
            )),
        }
    }
    assert!(
        failed.is_empty(),
        "{} missed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

#[test]
fn correct_words_are_kept() {
    let p = pair();
    let mut failed = vec![];
    for (list, lang) in [(UK_KEEP, Lang::Uk), (EN_KEEP, Lang::En)] {
        for &word in list {
            let v = run(&p, word, lang);
            if v != Verdict::Keep {
                failed.push(format!("{word}: {v:?} {}", debug_margin(word, lang)));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} false hints:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

#[test]
fn protected_tokens_are_kept() {
    let p = pair();
    for &(token, lang) in PROTECTED {
        assert_eq!(run(&p, token, lang), Verdict::Keep, "{token}");
        assert!(is_protected(token), "{token} should be protected");
    }
}

#[test]
fn case_is_preserved() {
    let p = pair();
    let cases = [
        ("Ghbdsn", Lang::En, "Привіт"),
        ("GHBDSN", Lang::En, "ПРИВІТ"),
        ("Rb]d", Lang::En, "Київ"),
        ("Руддщ", Lang::Uk, "Hello"),
        ("РУДДЩ", Lang::Uk, "HELLO"),
        ("Ьуфтштп", Lang::Uk, "Meaning"),
    ];
    for (typed, lang, want) in cases {
        match run(&p, typed, lang) {
            Verdict::Wrong { corrected, .. } => assert_eq!(corrected, want, "{typed}"),
            Verdict::Keep => panic!("{typed} should be flagged"),
        }
    }
}

#[test]
fn missing_alternative_is_kept() {
    // Some key has no character in the other layout.
    assert_eq!(check("ghbdsn", Lang::En, None), Verdict::Keep);
}

#[test]
fn apostrophe_variants_are_equal() {
    assert_eq!(normalize("м’ята"), "м'ята");
    assert_eq!(normalize("мʼята"), "м'ята");
    assert_eq!(normalize("ДОН’Т"), "дон'т");
}

#[test]
fn cases_count() {
    let n = UK_WORDS.len()
        + EN_WORDS.len()
        + UK_KEEP.len()
        + EN_KEEP.len()
        + PROTECTED.len()
        + 6
        + 1
        + 3;
    eprintln!("hand-written detector cases: {n}");
    assert!(n >= 300, "only {n} hand-written cases");
}
