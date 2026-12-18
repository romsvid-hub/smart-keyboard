// Typed access to the Rust settings store (src-tauri/src/settings.rs).

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Locale } from "./i18n/index.svelte";

export type CorrectionMode = "manual" | "auto";
export type SymbolAction = "copy" | "paste";
export type FixHotkey = "ctrlAltK" | "ctrlShiftK" | "off";

export interface Settings {
  language: Locale;
  launchAtLogin: boolean;
  soundEnabled: boolean;
  /** 0..100 */
  soundVolume: number;
  correctionMode: CorrectionMode;
  symbolAction: SymbolAction;
  selectionFix: boolean;
  fixHotkey: FixHotkey;
  disableInDevApps: boolean;
  pauseInFullscreen: boolean;
  excludedApps: string[];
  onboardingCompleted: boolean;
}

export function loadSettings(): Promise<Settings> {
  return invoke<Settings>("get_settings");
}

/** Saves and returns the value actually stored (sanitized by Rust). */
export function saveSettings(settings: Settings): Promise<Settings> {
  return invoke<Settings>("save_settings", { settings });
}

export function onSettingsChanged(cb: (s: Settings) => void): Promise<UnlistenFn> {
  return listen<Settings>("settings-changed", (e) => cb(e.payload));
}

export function getPaused(): Promise<boolean> {
  return invoke<boolean>("get_paused");
}

export function setPaused(paused: boolean): Promise<void> {
  return invoke("set_paused", { paused });
}

export function onPausedChanged(cb: (paused: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>("paused-changed", (e) => cb(e.payload));
}
