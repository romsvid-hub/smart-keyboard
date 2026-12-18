// Loads data/symbols.json and builds the search index once.
import raw from "../../../data/symbols.json";
import { buildIndex, type Category, type SymbolEntry } from "./search.ts";

const data = raw as unknown as { categories: Category[]; symbols: SymbolEntry[] };

export const categories: Category[] = data.categories;
export const symbols: SymbolEntry[] = data.symbols;
export const index = buildIndex(symbols);
