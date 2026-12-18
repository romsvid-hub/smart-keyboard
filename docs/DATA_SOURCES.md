# Data sources

Smart Keyboard ships two small language models, one for Ukrainian and one for English.
They let the detector tell a real word from a word typed in the wrong layout.
This page lists every source of text used to build them, with its license.

Only sources with a permissive license are allowed: public domain, CC0, MIT, BSD, Apache 2.0 or CC BY.
Sources under GPL, CC BY-SA, CC BY-NC or unclear terms are not used.

## What is in the models

Each model, `data/models/<lang>.txt`, contains:

- the alphabet of the language;
- counts of letter trigrams (three letters in a row, with word boundaries);
- a list of frequent words with their counts (up to 40 000 words).

The models contain no sentences. Nothing in them can identify a person.
They are compiled into the app. The app never downloads data.

## Sources

### 1. Mozilla Common Voice sentences

| | |
|---|---|
| Project | [Mozilla Common Voice](https://github.com/common-voice/common-voice) |
| Version | commit `f78faf8201084dd01ea4672475db742ac637e53d` |
| License of the text | CC0 1.0 (public domain dedication) |
| Files used | `server/data/uk/sentence-collector.txt`, `server/data/uk/ukrlib.com.ua-sampled-sentences.txt`, `server/data/en/sentence-collector.txt` |

The Common Voice README states that the sentence text in `server/data` comes from the Sentence Collector or the Wikipedia extractor and is released under CC0.
The repository code itself is MPL 2.0, but we use only the sentence text, not code.

Notes on each file:

- `uk/sentence-collector.txt` and `en/sentence-collector.txt`: sentences that volunteers submitted through the Sentence Collector. The collector accepts only CC0 or public-domain text.
- `uk/ukrlib.com.ua-sampled-sentences.txt`: added in Common Voice pull request #3332, "Add sentences from public domain Ukrainian texts available at ukrlib.com.ua". The texts are classic Ukrainian literature in the public domain.

Not used on purpose:

- `en/wiki.en.txt` and other Wikipedia extracts. Wikipedia text is CC BY-SA. Common Voice uses short extracts under its own legal review, but we keep to sources that are clearly permissive.
- `europarl-*` files (no English or Ukrainian files needed from them).

Every file is checked with SHA-256 before use. The hashes are in `scripts/build-models.mjs`.

### 2. Curated modern words

| | |
|---|---|
| Files | `data/words/uk-extra.txt`, `data/words/en-extra.txt` |
| Author | Smart Keyboard contributors |
| License | MIT, same as the code |

The Common Voice text is mostly literature, so modern words are rare in it: "файл", "кнопка", "дизайн", "keyboard", "email".
These short lists add such words. Each word counts as 50 occurrences in the word list and adds a small weight to the letter trigrams.

To add a word, put it on a new line in the right file and rebuild the models.
Add words that people really type, not rare terms or names.

## Held-out evaluation data

`data/eval/<lang>.txt` has 4 000 words from the same Common Voice sources.
They come from every 10th sentence, and those sentences are never used for training.
The tests use them to measure accuracy (see [TESTING.md](TESTING.md)). Same license: CC0.

## Rebuilding the models

```bash
node scripts/build-models.mjs
```

The script downloads the three files once into `.cache/corpus/` (this folder is not in git), checks the hashes, and writes `data/models/` and `data/eval/`.
Download is the only network access in the whole project, and it happens only on a developer machine, never in the app.

After a rebuild, run the tests:

```bash
cd src-tauri && cargo test detector -- --nocapture
```
