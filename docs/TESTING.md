# Testing

## Commands

```bash
npm test                 # frontend: symbol search
npm run check            # Svelte and TypeScript types
cd src-tauri
cargo test               # Rust: settings, recent symbols, layouts, detector
cargo clippy --all-targets
```

Windows code is checked from macOS with the Windows target:

```bash
rustup target add x86_64-pc-windows-msvc
cd src-tauri && cargo clippy --target x86_64-pc-windows-msvc
```

On macOS this needs a stand-in for the `llvm-rc` resource compiler (set the `RC` variable).
Full Windows builds run in CI.

## Layout detector

The detector (`src-tauri/src/detector/`) is a pure function: a word in, a verdict out.
Its tests use fixed copies of the US English and Ukrainian (PC) layouts from `src-tauri/src/layout/fixtures.rs`.
The app itself reads layouts from the operating system.

### Hand-written cases (399)

In `src-tauri/src/detector/tests.rs`:

| Group | Count | Expected result |
|---|---|---|
| Ukrainian words typed in the English layout | 119 | flagged, corrected to the right word |
| English words typed in the Ukrainian layout | 110 | flagged, corrected to the right word |
| Correct Ukrainian words, including names, slang, abbreviations, borrowed tech words | 66 | not flagged |
| Correct English and technical words: `github`, `npm`, `async`, `README`, `iPhone`, `JavaScript`, transliterated Ukrainian names | 70 | not flagged |
| Protected tokens: 1-2 keys, numbers, words with digits, URLs, emails, `@mentions`, `#tags`, camelCase, mixed scripts | 24 | never checked |
| Capitalization (`Ghbdsn` → `Привіт`, `РУДДЩ` → `HELLO`), apostrophes, missing keys | 6 tests | |

Four of the hand-written wrong-layout words ("файл", "дизайн", "кнопка", "keyboard") were missed before the curated word lists were added (see [DATA_SOURCES.md](DATA_SOURCES.md)).
All 399 cases pass now.

### Held-out accuracy

`held_out` takes 4 000 words per language from sentences never used for training.
Each word is checked twice: typed correctly, and typed in the wrong layout.

```bash
cd src-tauri && cargo test detector::tests::held_out -- --nocapture
```

Result for the current models:

| | Ukrainian | English |
|---|---|---|
| False hints on correct words | 0 of 4 000 (0.00%) | 0 of 4 000 (0.00%) |
| Wrong-layout words caught | 98.9% | 97.4% |
| Caught but corrected to a different word | 0 | 0 |

The test fails if false hints go above 0.3% or caught words go below 90%.

### What is missed, and why

Most misses are on purpose: the typed text is itself a real word.
For example, `рук` (English "her" typed in the Ukrainian layout) is a Ukrainian word, so it is left alone.
Other misses are rare names and words that look unusual in both languages.

### Limits of these numbers

- The held-out text is mostly literature. Real chats have more slang, names and English terms inside Ukrainian text.
- The detector does not check hyphenated words as a whole. The hyphen is on the same key in both layouts, so the live listener (stage 5) will treat it as a word boundary and check each part.
- The live listener (stage 5) decides where a word starts and ends. These tests start from a finished word.

Report a false hint as an issue with the word and the layout. Please do not paste private text.
