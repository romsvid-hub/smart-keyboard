// Symbol search and filtering. Pure functions, no DOM or Tauri imports,
// so they run under `node --test` as well.

export type CategoryId = "typography" | "currency" | "math" | "programming" | "language";

export interface SymbolEntry {
  char: string;
  /** Shown on the key instead of `char` when the char is invisible (spaces). */
  display?: string;
  categories: CategoryId[];
  uk: string;
  en: string;
  keywords: string[];
}

export interface Category {
  id: CategoryId;
  uk: string;
  en: string;
}

/** Lowercases and unifies apostrophes and dashes so "м'ята" finds "мʼята". */
export function normalize(text: string): string {
  return text
    .toLowerCase()
    .replace(/[ʼ’‘`']/g, "'")
    .replace(/[‐‑–—]/g, "-")
    .replace(/\s+/g, " ")
    .trim();
}

interface Indexed {
  entry: SymbolEntry;
  names: string[];
  keywords: string[];
}

export function buildIndex(symbols: SymbolEntry[]): Indexed[] {
  return symbols.map((entry) => ({
    entry,
    names: [normalize(entry.uk), normalize(entry.en)],
    keywords: entry.keywords.map(normalize),
  }));
}

/**
 * Scores one entry against a normalized query. 0 means no match.
 * Higher is better: exact char > exact name > name prefix > word prefix >
 * keyword prefix > substring.
 */
function score(item: Indexed, query: string): number {
  if (item.entry.char === query || normalize(item.entry.char) === query) return 100;
  let best = 0;
  for (const name of item.names) {
    if (name === query) best = Math.max(best, 90);
    else if (name.startsWith(query)) best = Math.max(best, 70);
    else if (name.split(/[\s(/-]+/).some((w) => w.startsWith(query))) best = Math.max(best, 60);
    else if (name.includes(query)) best = Math.max(best, 40);
  }
  for (const kw of item.keywords) {
    if (kw === query) best = Math.max(best, 80);
    else if (kw.startsWith(query)) best = Math.max(best, 50);
    else if (kw.includes(query)) best = Math.max(best, 30);
  }
  return best;
}

/**
 * Case-insensitive partial search over UA and EN names and keywords.
 * Returns matches best first; ties keep the data order.
 * Every word of a multi-word query must match.
 */
export function search(index: Indexed[], rawQuery: string): SymbolEntry[] {
  const query = normalize(rawQuery);
  if (!query) return index.map((i) => i.entry);

  const words = query.split(" ");
  const scored: Array<{ entry: SymbolEntry; score: number; order: number }> = [];
  index.forEach((item, order) => {
    // Whole query first (so "стрілка вправо" ranks the exact name highest),
    // otherwise all words must match somewhere.
    let s = score(item, query);
    if (!s && words.length > 1) {
      const parts = words.map((w) => score(item, w));
      if (parts.every((p) => p > 0)) s = Math.min(...parts);
    }
    if (s > 0) scored.push({ entry: item.entry, score: s, order });
  });
  scored.sort((a, b) => b.score - a.score || a.order - b.order);
  return scored.map((s) => s.entry);
}

export function inCategory(symbols: SymbolEntry[], category: CategoryId): SymbolEntry[] {
  return symbols.filter((s) => s.categories.includes(category));
}

/** Resolves stored recent chars back to entries, dropping unknown ones. */
export function recentEntries(symbols: SymbolEntry[], recent: string[]): SymbolEntry[] {
  const byChar = new Map(symbols.map((s) => [s.char, s]));
  return recent.map((c) => byChar.get(c)).filter((s): s is SymbolEntry => !!s);
}

export function codePoints(char: string): string {
  return [...char].map((c) => "U+" + c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")).join(" ");
}
