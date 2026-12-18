<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { t, setLocale } from "../../lib/i18n/index.svelte";
  import {
    loadSettings,
    saveSettings,
    onSettingsChanged,
    type Settings,
  } from "../../lib/settings";
  import Switch from "../../lib/components/Switch.svelte";
  import Segmented from "../../lib/components/Segmented.svelte";

  // Shortcut labels follow the platform conventions.
  const isMac = navigator.userAgent.includes("Mac");

  type Tab = "general" | "advanced";
  const tabs: Tab[] = ["general", "advanced"];

  let settings = $state<Settings | null>(null);
  let tab = $state<Tab>("general");
  let error = $state("");
  let newApp = $state("");
  let volume = $state(30);
  let tabButtons: HTMLButtonElement[] = $state([]);

  interface DetectionStatus {
    inputPermission: boolean;
    listening: boolean;
    accessibility: boolean;
  }
  let status = $state<DetectionStatus | null>(null);

  async function refreshStatus() {
    status = await invoke<DetectionStatus>("detection_status");
  }

  function apply(s: Settings) {
    settings = s;
    volume = s.soundVolume;
    setLocale(s.language);
  }

  onMount(() => {
    let unlisten: (() => void) | undefined;
    loadSettings().then(apply);
    onSettingsChanged(apply).then((fn) => (unlisten = fn));
    // Permissions are granted in System Settings: check again now and then.
    refreshStatus();
    const timer = setInterval(refreshStatus, 2000);
    return () => {
      unlisten?.();
      clearInterval(timer);
    };
  });

  // Every change saves at once, like macOS System Settings.
  async function update(patch: Partial<Settings>) {
    if (!settings) return;
    const next: Settings = { ...$state.snapshot(settings), ...patch };
    settings = next;
    try {
      apply(await saveSettings(next));
      error = "";
    } catch {
      error = t("settings.saveError");
    }
  }

  function addApp() {
    const value = newApp.trim();
    if (!value || !settings) return;
    update({ excludedApps: [...settings.excludedApps, value] });
    newApp = "";
  }

  function removeApp(app: string) {
    if (!settings) return;
    update({ excludedApps: settings.excludedApps.filter((a) => a !== app) });
  }

  function onTabKeydown(event: KeyboardEvent, index: number) {
    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
    event.preventDefault();
    const next = (index + (event.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length;
    tab = tabs[next];
    tabButtons[next]?.focus();
  }
</script>

<div class="window">
  <div class="tabs" role="tablist" aria-label={t("settings.tabs.label")}>
    {#each tabs as id, i (id)}
      <button
        bind:this={tabButtons[i]}
        type="button"
        role="tab"
        id="tab-{id}"
        class="tab"
        aria-selected={tab === id}
        aria-controls="panel-{id}"
        tabindex={tab === id ? 0 : -1}
        onclick={() => (tab = id)}
        onkeydown={(e) => onTabKeydown(e, i)}
      >
        {t(`settings.tabs.${id}`)}
      </button>
    {/each}
  </div>

  {#if !settings}
    <p class="loading">{t("settings.loading")}</p>
  {:else if tab === "general"}
    <div class="panel" role="tabpanel" id="panel-general" aria-labelledby="tab-general">
      {#if status}
        <section class="group">
          <div class="row">
            <div class="text">
              <span class="label">{t("settings.detection")}</span>
              {#if status.listening}
                <span class="hint ok">{t("settings.detection.on")}</span>
              {:else if !status.inputPermission}
                <span class="hint warn">{t("settings.detection.noInput")}</span>
                <span class="hint">{t("settings.detection.restart")}</span>
              {/if}
            </div>
            {#if !status.inputPermission}
              <button type="button" class="button" onclick={() => invoke("open_input_monitoring_settings")}>
                {t("settings.detection.open")}
              </button>
            {/if}
          </div>
          {#if !status.accessibility}
            <div class="row">
              <span class="hint warn">{t("settings.detection.noAccessibility")}</span>
              <button type="button" class="button" onclick={() => invoke("open_accessibility_settings")}>
                {t("settings.detection.open")}
              </button>
            </div>
          {/if}
        </section>
      {/if}
      <section class="group">
        <div class="row">
          <span class="label" id="lbl-language">{t("settings.language")}</span>
          <Segmented
            labelledby="lbl-language"
            value={settings.language}
            options={[
              { value: "uk", label: t("settings.language.uk") },
              { value: "en", label: t("settings.language.en") },
            ]}
            onchange={(language) => update({ language })}
          />
        </div>
        <div class="row">
          <div class="text">
            <span class="label" id="lbl-login">{t("settings.launchAtLogin")}</span>
            <span class="hint" id="hint-login">{t("settings.launchAtLogin.hint")}</span>
          </div>
          <Switch
            labelledby="lbl-login"
            describedby="hint-login"
            checked={settings.launchAtLogin}
            onchange={(launchAtLogin) => update({ launchAtLogin })}
          />
        </div>
      </section>

      <section class="group">
        <div class="row">
          <div class="text">
            <span class="label" id="lbl-sound">{t("settings.sound")}</span>
            <span class="hint" id="hint-sound">{t("settings.sound.hint")}</span>
          </div>
          <Switch
            labelledby="lbl-sound"
            describedby="hint-sound"
            checked={settings.soundEnabled}
            onchange={(soundEnabled) => update({ soundEnabled })}
          />
        </div>
        <div class="row" class:disabled={!settings.soundEnabled}>
          <label class="label" for="volume">{t("settings.volume")}</label>
          <div class="volume">
            <input
              id="volume"
              type="range"
              min="0"
              max="100"
              step="5"
              disabled={!settings.soundEnabled}
              bind:value={volume}
              onchange={() => update({ soundVolume: volume })}
            />
            <output for="volume" class="value">{volume}%</output>
          </div>
        </div>
      </section>

      <section class="group">
        <div class="row">
          <div class="text">
            <span class="label" id="lbl-correction">{t("settings.correction")}</span>
            <span class="hint" id="hint-correction">
              {t(`settings.correction.hint.${settings.correctionMode}`)}
            </span>
          </div>
          <Segmented
            labelledby="lbl-correction"
            describedby="hint-correction"
            value={settings.correctionMode}
            options={[
              { value: "manual", label: t("settings.correction.manual") },
              { value: "auto", label: t("settings.correction.auto") },
            ]}
            onchange={(correctionMode) => update({ correctionMode })}
          />
        </div>
        <div class="row stacked">
          <div class="text">
            <span class="label" id="lbl-symbol">{t("settings.symbolAction")}</span>
            <span class="hint" id="hint-symbol">
              {t(`settings.symbolAction.hint.${settings.symbolAction}`)}
            </span>
          </div>
          <Segmented
            labelledby="lbl-symbol"
            describedby="hint-symbol"
            value={settings.symbolAction}
            options={[
              { value: "copy", label: t("settings.symbolAction.copy") },
              { value: "paste", label: t("settings.symbolAction.paste") },
            ]}
            onchange={(symbolAction) => update({ symbolAction })}
          />
        </div>
      </section>

      <section class="group">
        <div class="row">
          <div class="text">
            <span class="label" id="lbl-selection">{t("settings.selectionFix")}</span>
            <span class="hint" id="hint-selection">{t("settings.selectionFix.hint")}</span>
          </div>
          <Switch
            labelledby="lbl-selection"
            describedby="hint-selection"
            checked={settings.selectionFix}
            onchange={(selectionFix) => update({ selectionFix })}
          />
        </div>
        <div class="row stacked">
          <div class="text">
            <span class="label" id="lbl-hotkey">{t("settings.fixHotkey")}</span>
            <span class="hint" id="hint-hotkey">{t("settings.fixHotkey.hint")}</span>
          </div>
          <Segmented
            labelledby="lbl-hotkey"
            describedby="hint-hotkey"
            value={settings.fixHotkey}
            options={[
              { value: "ctrlAltK", label: isMac ? "⌃⌥K" : "Ctrl+Alt+K" },
              { value: "ctrlShiftK", label: isMac ? "⌃⇧K" : "Ctrl+Shift+K" },
              { value: "off", label: t("settings.fixHotkey.off") },
            ]}
            onchange={(fixHotkey) => update({ fixHotkey })}
          />
        </div>
      </section>
    </div>
  {:else}
    <div class="panel" role="tabpanel" id="panel-advanced" aria-labelledby="tab-advanced">
      <section class="group">
        <div class="row">
          <div class="text">
            <span class="label" id="lbl-dev">{t("settings.devApps")}</span>
            <span class="hint" id="hint-dev">{t("settings.devApps.hint")}</span>
          </div>
          <div class="control-with-caption">
            <span class="caption" aria-hidden="true">{t("settings.devApps.toggle")}</span>
            <Switch
              labelledby="lbl-dev"
              describedby="hint-dev"
              checked={settings.disableInDevApps}
              onchange={(disableInDevApps) => update({ disableInDevApps })}
            />
          </div>
        </div>
        <div class="row">
          <div class="text">
            <span class="label" id="lbl-fs">{t("settings.fullscreen")}</span>
            <span class="hint" id="hint-fs">{t("settings.fullscreen.hint")}</span>
          </div>
          <div class="control-with-caption">
            <span class="caption" aria-hidden="true">{t("settings.fullscreen.toggle")}</span>
            <Switch
              labelledby="lbl-fs"
              describedby="hint-fs"
              checked={settings.pauseInFullscreen}
              onchange={(pauseInFullscreen) => update({ pauseInFullscreen })}
            />
          </div>
        </div>
      </section>

      <section class="group" aria-labelledby="lbl-excluded">
        <div class="row stacked">
          <div class="text">
            <span class="label" id="lbl-excluded">{t("settings.excluded")}</span>
            <span class="hint">{t("settings.excluded.hint")}</span>
          </div>
        </div>
        {#if settings.excludedApps.length === 0}
          <p class="empty">{t("settings.excluded.empty")}</p>
        {:else}
          <ul class="apps">
            {#each settings.excludedApps as app (app)}
              <li class="app">
                <span class="app-id">{app}</span>
                <button
                  type="button"
                  class="remove"
                  aria-label={t("settings.excluded.remove", { app })}
                  onclick={() => removeApp(app)}
                >
                  <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
                    <path d="M2 2l8 8M10 2l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
                  </svg>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
        <form
          class="add"
          onsubmit={(e) => {
            e.preventDefault();
            addApp();
          }}
        >
          <input
            class="field"
            type="text"
            aria-label={t("settings.excluded.inputLabel")}
            placeholder={t("settings.excluded.placeholder")}
            spellcheck="false"
            autocomplete="off"
            bind:value={newApp}
          />
          <button type="submit" class="button" disabled={!newApp.trim()}>
            {t("settings.excluded.add")}
          </button>
        </form>
      </section>

      <section class="group">
        <div class="row">
          <div class="text">
            <span class="label">{t("settings.passwords")}</span>
            <span class="hint">{t("settings.passwords.hint")}</span>
          </div>
          <span class="locked">
            <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
              <rect x="3" y="7" width="10" height="7" rx="1.5" fill="currentColor" />
              <path d="M5 7V5a3 3 0 016 0v2" fill="none" stroke="currentColor" stroke-width="1.6" />
            </svg>
            {t("settings.passwords.value")}
          </span>
        </div>
      </section>
    </div>
  {/if}

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
</div>

<style>
  :global(body) {
    background: var(--sk-color-window);
  }
  .window {
    display: flex;
    flex-direction: column;
    gap: var(--sk-space-4);
    min-height: 100%;
    padding: var(--sk-space-4) var(--sk-space-5) var(--sk-space-6);
  }

  .tabs {
    display: flex;
    align-self: center;
    padding: 2px;
    gap: 2px;
    border-radius: var(--sk-radius-md);
    background: var(--sk-color-switch-off);
  }
  .tab {
    min-width: 110px;
    padding: 4px var(--sk-space-4);
    border: none;
    border-radius: var(--sk-radius-sm);
    background: transparent;
  }
  .tab[aria-selected="true"] {
    background: var(--sk-color-control);
    box-shadow: var(--sk-shadow-control);
    font-weight: var(--sk-font-weight-medium);
  }

  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sk-space-4);
  }

  .group {
    border-radius: var(--sk-radius-lg);
    background: var(--sk-color-group);
    box-shadow: 0 0 0 0.5px var(--sk-color-separator);
    overflow: hidden;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sk-space-4);
    min-height: 44px;
    padding: var(--sk-space-2) var(--sk-space-3);
  }
  .row + .row {
    border-top: 0.5px solid var(--sk-color-separator);
  }
  .row.stacked {
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sk-space-2);
  }
  .row.disabled .label {
    color: var(--sk-color-text-secondary);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .label {
    font-weight: var(--sk-font-weight-regular);
  }
  .hint,
  .caption {
    color: var(--sk-color-text-secondary);
    font-size: var(--sk-font-size-caption);
  }
  .control-with-caption {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--sk-space-2);
  }

  .volume {
    display: flex;
    align-items: center;
    gap: var(--sk-space-2);
  }
  .volume input {
    width: 180px;
    accent-color: var(--sk-color-accent);
  }
  .value {
    width: 3.5ch;
    color: var(--sk-color-text-secondary);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .empty {
    margin: 0;
    padding: 0 var(--sk-space-3) var(--sk-space-2);
    color: var(--sk-color-text-secondary);
  }
  .apps {
    margin: 0;
    padding: 0 var(--sk-space-3);
    list-style: none;
  }
  .app {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 30px;
    border-top: 0.5px solid var(--sk-color-separator);
  }
  .app-id {
    font-family: var(--sk-font-family-mono);
    font-size: var(--sk-font-size-callout);
    -webkit-user-select: text;
    user-select: text;
  }
  .remove {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--sk-color-text-secondary);
  }
  .remove:hover {
    background: var(--sk-color-control-hover);
    color: var(--sk-color-danger);
  }

  .add {
    display: flex;
    gap: var(--sk-space-2);
    padding: var(--sk-space-2) var(--sk-space-3) var(--sk-space-3);
  }
  .field {
    flex: 1;
    min-width: 0;
    padding: 4px var(--sk-space-2);
    border: 0.5px solid var(--sk-color-border);
    border-radius: var(--sk-radius-sm);
    background: var(--sk-color-field);
    -webkit-user-select: text;
    user-select: text;
  }
  .field::placeholder {
    color: var(--sk-color-text-tertiary);
  }
  .ok {
    color: var(--sk-color-success);
  }
  .warn {
    color: var(--sk-color-danger);
  }
  .button {
    padding: 4px var(--sk-space-3);
    border: none;
    border-radius: var(--sk-radius-sm);
    background: var(--sk-color-control);
    box-shadow: var(--sk-shadow-control);
  }
  .button:hover:not(:disabled) {
    background: var(--sk-color-control-hover);
  }
  .button:active:not(:disabled) {
    background: var(--sk-color-control-pressed);
  }
  .button:disabled {
    color: var(--sk-color-text-tertiary);
  }

  .locked {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: var(--sk-space-1);
    color: var(--sk-color-text-secondary);
  }

  .loading,
  .error {
    margin: 0;
    text-align: center;
  }
  .error {
    color: var(--sk-color-danger);
  }
</style>
