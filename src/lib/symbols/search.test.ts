// Run with: npm test
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { buildIndex, search, inCategory, recentEntries, normalize, codePoints } from "./search.ts";
import type { SymbolEntry, Category } from "./search.ts";

const data = JSON.parse(
  readFileSync(new URL("../../../data/symbols.json", import.meta.url), "utf8"),
) as { categories: Category[]; symbols: SymbolEntry[] };
const index = buildIndex(data.symbols);
const first = (q: string) => search(index, q)[0]?.char;

test("data: every symbol has names, keywords and known categories", () => {
  const ids = new Set(data.categories.map((c) => c.id));
  for (const s of data.symbols) {
    assert.ok(s.char.length > 0, "char");
    assert.ok(s.uk && s.en, `names for ${s.char}`);
    assert.ok(s.keywords.length > 0, `keywords for ${s.char}`);
    assert.ok(s.categories.length > 0, `categories for ${s.char}`);
    for (const c of s.categories) assert.ok(ids.has(c), `category ${c}`);
  }
});

test("data: no duplicate chars", () => {
  const seen = new Set<string>();
  for (const s of data.symbols) {
    assert.ok(!seen.has(s.char), `duplicate ${JSON.stringify(s.char)}`);
    seen.add(s.char);
  }
});

test("data: category order matches the concept", () => {
  assert.deepEqual(
    data.categories.map((c) => c.id),
    ["typography", "currency", "math", "programming", "language"],
  );
});

test("data: every category from the concept has its key symbols", () => {
  const has = (cat: Parameters<typeof inCategory>[1], chars: string[]) => {
    const list = inCategory(data.symbols, cat).map((s) => s.char);
    for (const c of chars) assert.ok(list.includes(c), `${c} in ${cat}`);
  };
  has("typography", ["«", "»", "„", "ʼ", "—", "-", "…", "№", "§", "©", "®", "™", "°", "\u00a0"]);
  has("currency", ["₴", "€", "$", "£", "¥", "₿", "¢", "₣", "₹", "₺", "zł"]);
  has("math", ["±", "×", "÷", "≠", "≈", "≤", "≥", "∞", "√", "∑", "%", "‰", "→", "←", "↑", "↓", "⇒", "↔"]);
  has("programming", ["`", "~", "{", "}", "[", "]", "|", "\\", "^", "<", ">", "@", "#", "$", "&"]);
  has("language", ["ґ", "Ґ", "ї", "є", "é", "ü", "ł", "ç", "ñ", "⌘", "⌥", "⇧", "⌃", "⏎"]);
});

test("acceptance: гривня, тильда, hryvnia, backtick", () => {
  assert.equal(first("гривня"), "₴");
  assert.equal(first("тильда"), "~");
  assert.equal(first("hryvnia"), "₴");
  assert.equal(first("backtick"), "`");
});

test("search is case-insensitive and partial", () => {
  assert.equal(first("ГРИВ"), "₴");
  assert.equal(first("Euro"), "€");
  assert.equal(first("тиль"), "~");
  assert.equal(first("back"), "`");
});

test("multi-word and concept examples", () => {
  assert.equal(first("стрілка вправо"), "→");
  assert.equal(first("не дорівнює"), "≠");
  assert.equal(first("апостроф"), "ʼ");
  assert.equal(first("right arrow"), "→");
});

test("searching by the symbol itself", () => {
  assert.equal(first("€"), "€");
  assert.equal(first("₴"), "₴");
});

test("apostrophe variants are unified", () => {
  assert.equal(normalize("Мʼята"), normalize("м'ята"));
});

test("empty query returns everything, no match returns nothing", () => {
  assert.equal(search(index, "  ").length, data.symbols.length);
  assert.equal(search(index, "zzzzqqq").length, 0);
});

test("recent entries keep order and drop unknown chars", () => {
  const r = recentEntries(data.symbols, ["€", "not-a-symbol", "₴"]);
  assert.deepEqual(r.map((s) => s.char), ["€", "₴"]);
});

test("code points", () => {
  assert.equal(codePoints("₴"), "U+20B4");
  assert.equal(codePoints("zł"), "U+007A U+0142");
});
