//! Test-only layout tables: US English and Ukrainian (PC / Windows
//! standard), keyed by position on an ANSI keyboard. The app itself never
//! uses these: real tables come from the OS (see layout/macos.rs, win.rs).

use super::{KeyLayout, KeyStroke, Lang, LayoutPair};

// Rows of the ANSI main block, unshifted and shifted, left to right:
// ` 1 2 3 4 5 6 7 8 9 0 - = | q..] \ | a..' | z../
const US: [&str; 2] = [
    "`1234567890-=qwertyuiop[]\\asdfghjkl;'zxcvbnm,./",
    "~!@#$%^&*()_+QWERTYUIOP{}|ASDFGHJKL:\"ZXCVBNM<>?",
];
const UK_PC: [&str; 2] = [
    "'1234567890-=йцукенгшщзхї\\фівапролджєячсмитьбю.",
    "ʼ!\"№;%:?*()_+ЙЦУКЕНГШЩЗХЇ/ФІВАПРОЛДЖЄЯЧСМИТЬБЮ,",
];

fn table(id: &str, lang: Lang, rows: [&str; 2]) -> KeyLayout {
    let mut entries = Vec::new();
    for (shift, row) in [(false, rows[0]), (true, rows[1])] {
        for (i, ch) in row.chars().enumerate() {
            entries.push((
                KeyStroke {
                    code: i as u16,
                    shift,
                },
                ch,
            ));
        }
    }
    KeyLayout::new(id, lang, entries)
}

pub fn pair() -> LayoutPair {
    LayoutPair {
        uk: table("fixture.uk-pc", Lang::Uk, UK_PC),
        en: table("fixture.us", Lang::En, US),
    }
}
