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

## Live typing

### Automated

`src-tauri/src/typing/engine.rs` has tests for the word buffer: word boundaries, punctuation keys that are letters in the other layout (`lj,hbq` → `добрий`), Backspace, Reset, Enter (copy only), Caps Lock, digits, mixed layouts and keys from a third layout.

`src-tauri/src/sound/mod.rs` checks the generated sound file: a valid WAV that starts and ends in silence.

### Manual check on macOS

The listener needs two permissions. In development they belong to the terminal app that runs `npm run tauri dev`, not to Smart Keyboard:

- **Input Monitoring**: to read key presses. Without it, Settings shows "Needs the Input Monitoring permission".
- **Accessibility**: to fix words in place. Without it, a click copies the correction instead.

Steps:

1. Open Notes or TextEdit. Switch to the English layout and type `ghbdsn ` (with the space).
2. A short sound plays and the hint `ghbdsn → привіт` appears under the text caret (near the mouse pointer in apps that do not report the caret). Typing goes on in Notes: the hint never takes focus.
3. Click the hint. The word becomes `привіт ` and the caret stays after it.
4. Type `ghbdsn ` again, then type one more letter, then click the hint. The text is not changed; "Copied" appears and `привіт` is on the clipboard.
5. Type `ghbdsn ` and wait: the hint goes away after about 4 seconds. Type `ghbdsn ` and keep typing a next word: the hint goes away at the end of that word.
6. Ukrainian layout: type `руддщ ` → hint `руддщ → hello`.
7. Normal text in both layouts gives no hints: `привіт, як справи?`, `hello, world`.
8. Settings > Correction > Automatic: `ghbdsn ` is replaced right away and the hint says "Fixed".
9. Pause from the tray menu: no hints and no sound.
10. A password field (for example the Mac login dialog or a website password): macOS turns on Secure Input, and the listener receives nothing.

## Caret, exclusions and selection fix

### Automated

- `src-tauri/src/selection.rs`: whole sentences in the wrong layout, one wrong word in a correct sentence, short words that follow the sentence, punctuation, line breaks, correct text left alone, hotkey mode.
- `src-tauri/src/exclusions.rs`: password fields, our own windows, terminals and code editors, full-screen apps, the user's list (case and `*` prefix).
- `src-tauri/src/hint_window.rs`: hint placement under the caret, above it near the screen bottom, inside the screen, on a second display.

### Manual check on macOS

Needs Accessibility as well as Input Monitoring (see above).

Caret position. Type `ghbdsn ` in each app; the hint should sit under the word:

| App | Expected |
| --- | --- |
| Notes, TextEdit, Mail | under the caret |
| Safari (a text field, a `contenteditable` editor) | under the caret |
| Chrome, Edge, Firefox | under the caret, or near the mouse if the browser does not report it |
| Telegram, Slack, other Electron apps | near the mouse (known limitation) |

Exclusions:

1. Terminal, iTerm, VS Code: no hints (Settings > Advanced > Terminals and code editors is on). Turn the switch off: hints appear there too.
2. Add `com.apple.TextEdit` to Excluded apps: no hints in TextEdit. Remove it: hints are back.
3. Typing in the Smart Keyboard search field or settings: no hints.
4. A password field in Safari: no hints and nothing is read.
5. A full-screen game or video: no hints. A full-screen Notes window: hints still appear (a text field has focus).

Selection fix:

1. In Notes type `ghbdsn yf dct` with the space key, ignore the hint, then select the text with the mouse. After a moment the hint `ghbdsn yf dct → привіт на все` appears under the selection, without a sound.
2. Click it: the selection is replaced by `привіт на все`.
3. Select a normal sentence (`привіт як справи`): no hint.
4. Double-click a single wrong word, Shift+arrows, Cmd+A: each shows the hint.
5. Select wrong text, then press an arrow key or click elsewhere: the hint disappears. If it was still visible, a click copies the fix instead of replacing.
6. Hotkey ⌃⌥K with wrong text selected: the text is fixed at once and "Fixed" appears.
7. Hotkey with nothing selected while a word hint is on screen: works like a click on the hint.
8. Hotkey in Telegram (selection not visible to accessibility): the text is fixed through Cmd+C; the clipboard keeps what it had before.
9. Settings > Fix hotkey > Off: the hotkey does nothing. Settings > Hint after selecting text off: selecting shows no hint, the hotkey still works.

## Onboarding

### Manual check on macOS

To see it again as a new user, set `"onboardingCompleted": false` in `settings.json` (in `~/Library/Application Support/org.smartkeyboard.desktop/`) and restart, or use the tray menu item "Getting started".

1. First launch: the window "Welcome" opens by itself, centered.
2. Without permissions: both rows show "Allow". "Allow" for Input Monitoring opens System Settings at Privacy & Security > Input Monitoring; "Allow" for Accessibility shows the macOS dialog.
3. After granting: the rows turn into "✓ Allowed" within two seconds. If Input Monitoring is on but detection did not start, "Restart" appears and restarts the app.
4. Try it: type `ghbdsn ` in the field. The hint appears with a sound; a click turns the word into `привіт `. Typing anywhere else in our own windows (search, settings) still shows no hints.
5. "Next" and "Back" move between the 3 screens; the dots show the step; Escape or "Skip" closes the window.
6. "Start", "Skip" or closing the window: the symbols window opens (not after closing), and the introduction does not come back on the next launch.
7. Screen 3 shows the hotkey chosen in Settings, or no hotkey sentence when it is off.
8. Switch the language in Settings while the window is open: texts and the window title follow.
9. Windows: there is no permissions block; the try field works right away.

