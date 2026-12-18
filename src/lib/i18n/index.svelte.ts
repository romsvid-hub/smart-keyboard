// Minimal i18n: flat dictionaries and a reactive current locale.
//
// Usage in components: {t("settings.title")}, t("key", { app: "x" }).
// Because `t` reads the reactive `locale`, templates update when it changes.

import uk from "./uk.json";
import en from "./en.json";

export type Locale = "uk" | "en";

type Dict = Record<string, string>;
const dictionaries: Record<Locale, Dict> = { uk, en };

let locale = $state<Locale>("uk");

export function getLocale(): Locale {
  return locale;
}

export function setLocale(next: Locale): void {
  locale = next;
  document.documentElement.lang = next;
}

export function t(key: string, vars?: Record<string, string | number>): string {
  const text = dictionaries[locale][key] ?? dictionaries.uk[key] ?? key;
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in vars ? String(vars[name]) : match,
  );
}
