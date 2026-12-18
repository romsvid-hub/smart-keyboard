# Smart Keyboard

[Українською](README.uk.md)

Smart Keyboard is a small free app for macOS and Windows. It lives in the menu bar (macOS) or in the tray (Windows) and does two things:

- **Fixes the wrong keyboard layout.** Type `ghbdsn` when you meant «привіт», and a hint appears next to the word. One click fixes it. The same works for several words in a row, for whole sentences and for selected text.
- **Gives you the symbols that are not on your keyboard.** Dashes, quotes, the hryvnia sign, arrows, math and code symbols. Search in English or Ukrainian, then click to copy or paste.

The layout pair is Ukrainian and English. The app works offline and never sends anything anywhere.

<!-- Screenshots: add docs/images/*.png and link them here before the first release. -->

## Status

Version 0.1.0, the first public version.

- **macOS:** developed and tested on macOS 26 (Apple Silicon). The installer works on Apple Silicon and Intel Macs.
- **Windows:** the code builds and passes the tests, but it has not been tested by hand yet. Expect rough edges and please report them.

## Install

Download the installer for your system from the Releases page of this repository.

| System | File |
|---|---|
| macOS (Apple Silicon and Intel) | `Smart.Keyboard_<version>_universal.dmg` |
| Windows | `Smart.Keyboard_<version>_x64-setup.exe` or `.msi` |

The builds are **not signed** with an Apple or Microsoft certificate yet. Both systems warn you the first time. The source code is open, so you can check what the app does or build it yourself.

### macOS

1. Open the `.dmg` and drag Smart Keyboard to Applications.
2. Open the app. macOS says it cannot check the developer.
3. Open System Settings, then Privacy & Security. Scroll down and click **Open Anyway** next to Smart Keyboard. Confirm with your password.

If macOS says the app "is damaged and can't be opened", it is the download quarantine flag, not real damage. Remove the flag in Terminal, then open the app again:

```bash
xattr -dr com.apple.quarantine "/Applications/Smart Keyboard.app"
```

On first launch, a short introduction asks for two permissions:

- **Input Monitoring**, to notice words typed in the wrong layout. After you allow it, restart the app (the introduction has a button for that).
- **Accessibility**, to fix words in place and to show the hint next to the text cursor.

The symbol keyboard works without any permission.

**After you install a new version, give the permissions again.** macOS ties the permissions of an unsigned app to that exact build. The switches in System Settings stay on, but they do not work for the new version, so no hints appear. Quit Smart Keyboard, clear its old permissions with these commands, then open the app and allow both again:

```bash
tccutil reset ListenEvent org.smartkeyboard.desktop
tccutil reset Accessibility org.smartkeyboard.desktop
```

The commands only touch Smart Keyboard. You can also do the same by hand: in System Settings, Privacy & Security, select Smart Keyboard in Input Monitoring and in Accessibility, click "−", then add it again.

### Windows

1. Run the installer.
2. If you see "Windows protected your PC", click **More info**, then **Run anyway**.

Windows needs no extra permissions.

## How to use

- **Fix a word.** Type as usual. When a word is in the wrong layout, a hint like `ghbdsn → привіт` appears. Click it, or press the fix hotkey. You can keep typing: the hint stays for a couple of words, and a click still fixes the right word.
- **Fix selected text.** Select a word or a sentence typed in the wrong layout. A hint offers the fix. Or press the fix hotkey to fix the selection at once.
- **Fix hotkey.** Ctrl+Option+K on macOS, Ctrl+Alt+K on Windows. You can change it to Ctrl+Shift+K or turn it off in Settings.
- **Symbols.** Click the menu bar or tray icon. Search by name («гривня», «dash», «arrow») or use the categories. Symbols you used in the last 30 days come first.
- **Pause.** Right-click the icon and choose Pause.
- **Settings.** Right-click the icon and choose Settings. You can change the language (Ukrainian or English), the sound, automatic correction, what a click on a symbol does, and the list of excluded apps.

The app stays quiet in password fields (always), in terminals and code editors, and in full-screen games. The last two can be changed in Settings.

## Privacy

- No network access at all: no telemetry, no analytics, no update checks.
- What you type stays in memory, and only for the current word (and while a hint is visible). It is never written to disk or to a log.
- Only two files are saved on disk: your settings (`settings.json`) and your recent symbols (`recent.json`). They are in `~/Library/Application Support/org.smartkeyboard.desktop/` on macOS and in `%APPDATA%\org.smartkeyboard.desktop\` on Windows.
- The keyboard listener only listens. It never blocks or changes your key presses.
- Password fields are always skipped.

To uninstall, delete the app and the folder above.

## How it works

The app compares each finished word with two small language models, one for Ukrainian and one for English. The models hold letter trigrams and a list of frequent words, built from public-domain text. On 4 000 held-out words per language, the detector gave no false hints and caught 98.9% (Ukrainian) and 97.4% (English) of words typed in the wrong layout. See [docs/TESTING.md](docs/TESTING.md) and [docs/DATA_SOURCES.md](docs/DATA_SOURCES.md).

The full product description is in [docs/CONCEPT.md](docs/CONCEPT.md) (in Ukrainian).

## Build from source

You need:

- [Rust](https://rustup.rs) 1.80 or newer;
- [Node.js](https://nodejs.org) LTS;
- the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system (Xcode Command Line Tools on macOS, Microsoft C++ Build Tools and WebView2 on Windows).

```bash
npm ci
npm run tauri dev      # run the app in development mode
npm run tauri build    # build the installers into src-tauri/target/release/bundle
```

In development mode on macOS, the permissions belong to the app you run the command from (for example Terminal), not to Smart Keyboard.

Tests and checks are described in [docs/TESTING.md](docs/TESTING.md).

## Built with

[Tauri 2](https://v2.tauri.app), Rust, [Svelte 5](https://svelte.dev) and TypeScript.

## Contributing

Bug reports, false hints, new symbols and translations are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE). Copyright (c) 2026 Roman Sviderskyi.
