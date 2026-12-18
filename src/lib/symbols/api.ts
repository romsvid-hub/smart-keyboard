// Calls into Rust for clipboard, paste and recent symbols.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type SymbolOutcome = "copied" | "pasted" | "copiedNeedsPermission" | "copiedNoTarget";

export interface SymbolResult {
  outcome: SymbolOutcome;
  recent: string[];
}

export interface PasteAvailability {
  permission: boolean;
  target: boolean;
}

export const getRecent = () => invoke<string[]>("get_recent");
export const copySymbol = (symbol: string) => invoke<SymbolResult>("copy_symbol", { symbol });
export const pasteSymbol = (symbol: string) => invoke<SymbolResult>("paste_symbol", { symbol });
export const pasteAvailable = () => invoke<PasteAvailability>("paste_available");
export const openAccessibilitySettings = () => invoke("open_accessibility_settings");
export const hideSymbols = () => invoke("hide_symbols");

export function onRecentChanged(cb: (recent: string[]) => void): Promise<UnlistenFn> {
  return listen<string[]>("recent-changed", (e) => cb(e.payload));
}

export function onSymbolsShown(cb: () => void): Promise<UnlistenFn> {
  return listen("symbols-shown", () => cb());
}
