# Contributing

Thank you for helping. Issues and pull requests are welcome in English or Ukrainian.

## Report a false hint or a missed word

Open an issue with the "Layout detection" template. Give:

- the word, as you typed it and as you meant it;
- the keyboard layouts you have (for example "Ukrainian (PC)" and "U.S.");
- the app where it happened.

**Do not paste private text.** One or two words are enough.

## Report a bug

Open an issue with the "Bug report" template. Say what you did, what you expected and what happened, plus your system version. If you run the app from source, the terminal log helps. It shows app names and lengths only, never what you typed.

## Add a symbol

Symbols are in [`data/symbols.json`](data/symbols.json). Each entry looks like this:

```json
{
  "char": "«",
  "categories": ["typography"],
  "uk": "Лапки-ялинки відкривні",
  "en": "Left guillemet",
  "keywords": ["лапки", "ялинки", "quote", "guillemet"]
}
```

Give a Ukrainian and an English name, and keywords in both languages that people would search for. Run `npm test` after the change.

## Add a word to the language models

If a common modern word is missed, add it to `data/words/uk-extra.txt` or `data/words/en-extra.txt`, one word per line. Then rebuild the models and run the detector tests. [docs/DATA_SOURCES.md](docs/DATA_SOURCES.md) explains how. Add words that people really type, not rare terms or names.

## Translate the interface

The interface texts are in `src/lib/i18n/uk.json` and `src/lib/i18n/en.json`. Both files must have the same keys. Menu and window titles are in `src-tauri/src/labels.rs`.

Style for interface texts:

- short, plain words;
- one name for one thing (for example, always "hint", never "popup" for the same thing);
- no em dash (U+2014) in interface texts and docs. Use a period, comma or colon.

## Change the code

1. Read [docs/CONCEPT.md](docs/CONCEPT.md) for how the app should behave.
2. Set up the tools from the "Build from source" section of the [README](README.md).
3. Make the change and add tests where you can.
4. Run the checks from [docs/TESTING.md](docs/TESTING.md). CI runs the same checks on macOS and Windows:

   ```bash
   npm run check && npm test && npm run build
   cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
   ```

5. Use [Conventional Commits](https://www.conventionalcommits.org) for commit messages, for example `fix: keep the hint after Backspace`.

Rules that are not negotiable:

- No network access, telemetry or analytics.
- Never log or save what the user types.
- The keyboard listener only listens. It never blocks or changes key presses.
- Password fields are always skipped.

By contributing, you agree that your work is released under the [MIT License](LICENSE).
