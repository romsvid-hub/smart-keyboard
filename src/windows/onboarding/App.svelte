<script lang="ts">
  // First-run introduction (docs/CONCEPT.md, 7): three short screens,
  // each can be skipped. On macOS the first one also asks for permissions.
  import { onMount, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { t, setLocale } from "../../lib/i18n/index.svelte";
  import { loadSettings, onSettingsChanged, type Settings } from "../../lib/settings";

  const isMac = navigator.userAgent.includes("Mac");
  const STEPS = 3;

  interface DetectionStatus {
    inputPermission: boolean;
    listening: boolean;
    accessibility: boolean;
  }

  let step = $state(0);
  let status = $state<DetectionStatus | null>(null);
  let settings = $state<Settings | null>(null);
  let tryText = $state("");
  // Input Monitoring is granted, but the listener has not started yet.
  let grantedAt = $state<number | null>(null);
  let heading: HTMLHeadingElement | undefined = $state();

  const ready = $derived(!!status?.listening);
  const needsRestart = $derived(
    !!status && status.inputPermission && !status.listening && grantedAt !== null && Date.now() - grantedAt > 4000,
  );
  const hotkey = $derived.by(() => {
    switch (settings?.fixHotkey) {
      case "ctrlShiftK":
        return isMac ? "⌃⇧K" : "Ctrl+Shift+K";
      case "off":
        return null;
      default:
        return isMac ? "⌃⌥K" : "Ctrl+Alt+K";
    }
  });

  async function refreshStatus() {
    const next = await invoke<DetectionStatus>("detection_status");
    if (next.inputPermission && !next.listening && grantedAt === null) grantedAt = Date.now();
    status = next;
  }

  onMount(() => {
    let unlisten: (() => void) | undefined;
    loadSettings().then((s) => {
      settings = s;
      setLocale(s.language);
    });
    onSettingsChanged((s) => {
      settings = s;
      setLocale(s.language);
    }).then((fn) => (unlisten = fn));
    // Permissions change in System Settings: check again now and then.
    refreshStatus();
    const timer = setInterval(refreshStatus, 1500);
    return () => {
      unlisten?.();
      clearInterval(timer);
      invoke("set_try_field", { active: false });
    };
  });

  async function go(next: number) {
    step = next;
    await tick();
    heading?.focus();
  }

  const finish = () => invoke("finish_onboarding");

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") finish();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="window">
  <main class="page" aria-live="polite">
    {#if step === 0}
      <h1 bind:this={heading} tabindex="-1">{t("onboarding.welcome.title")}</h1>
      <p class="lead">{t("onboarding.welcome.lead")}</p>
      <p class="privacy">
        <span aria-hidden="true">🔒</span>
        {t("onboarding.welcome.privacy")}
      </p>

      {#if isMac && status}
        <section class="group" aria-labelledby="perm-title">
          <h2 id="perm-title" class="group-title">{t("onboarding.perm.title")}</h2>
          <div class="row">
            <div class="text">
              <span class="label">{t("onboarding.perm.input")}</span>
              <span class="hint">{t("onboarding.perm.input.why")}</span>
            </div>
            {#if status.listening}
              <span class="ok">✓ {t("onboarding.perm.granted")}</span>
            {:else if needsRestart}
              <button type="button" class="button primary" onclick={() => invoke("restart_app")}>
                {t("onboarding.perm.restart")}
              </button>
            {:else}
              <button type="button" class="button" onclick={() => invoke("open_input_monitoring_settings")}>
                {t("onboarding.perm.grant")}
              </button>
            {/if}
          </div>
          <div class="row">
            <div class="text">
              <span class="label">{t("onboarding.perm.accessibility")}</span>
              <span class="hint">{t("onboarding.perm.accessibility.why")}</span>
            </div>
            {#if status.accessibility}
              <span class="ok">✓ {t("onboarding.perm.granted")}</span>
            {:else}
              <button
                type="button"
                class="button"
                onclick={async () => {
                  if (!(await invoke<boolean>("request_accessibility"))) invoke("open_accessibility_settings");
                }}
              >
                {t("onboarding.perm.grant")}
              </button>
            {/if}
          </div>
          {#if needsRestart}
            <p class="note">{t("onboarding.perm.restartWhy")}</p>
          {/if}
        </section>
      {/if}

      <section class="group try" aria-labelledby="try-title">
        <h2 id="try-title" class="group-title">{t("onboarding.try.title")}</h2>
        {#if ready}
          <label class="hint" for="try">{t("onboarding.try.prompt")}</label>
          <input
            id="try"
            class="field"
            type="text"
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
            placeholder="ghbdsn"
            bind:value={tryText}
            onfocus={() => invoke("set_try_field", { active: true })}
            onblur={() => invoke("set_try_field", { active: false })}
          />
          <p class="hint">{t("onboarding.try.after")}</p>
        {:else}
          <p class="hint">{t("onboarding.try.waiting")}</p>
        {/if}
      </section>
    {:else if step === 1}
      <h1 bind:this={heading} tabindex="-1">{t("onboarding.symbols.title")}</h1>
      <p class="lead">{t(isMac ? "onboarding.symbols.lead.mac" : "onboarding.symbols.lead.win")}</p>
      <div class="keys" aria-hidden="true">
        {#each ["«", "»", "₴", "€", "→", "≈", "№", "©"] as key (key)}
          <span class="key">{key}</span>
        {/each}
      </div>
      <ul class="list">
        <li>{t("onboarding.symbols.search")}</li>
        <li>{t("onboarding.symbols.filters")}</li>
        <li>{t("onboarding.symbols.click")}</li>
        <li>{t("onboarding.symbols.recent")}</li>
      </ul>
    {:else}
      <h1 bind:this={heading} tabindex="-1">{t("onboarding.more.title")}</h1>
      <ul class="list">
        <li>
          <strong>{t("onboarding.more.selection.title")}</strong>
          {t("onboarding.more.selection")}
          {#if hotkey}{t("onboarding.more.hotkey", { key: hotkey })}{/if}
        </li>
        <li>
          <strong>{t("onboarding.more.pause.title")}</strong>
          {t(isMac ? "onboarding.more.pause.mac" : "onboarding.more.pause.win")}
        </li>
        <li>
          <strong>{t("onboarding.more.quiet.title")}</strong>
          {t("onboarding.more.quiet")}
        </li>
        <li>
          <strong>{t("onboarding.more.settings.title")}</strong>
          {t("onboarding.more.settings")}
        </li>
      </ul>
      <button type="button" class="button" onclick={() => invoke("open_settings")}>
        {t("onboarding.more.openSettings")}
      </button>
    {/if}
  </main>

  <footer class="footer">
    <button type="button" class="link" onclick={finish}>{t("onboarding.skip")}</button>
    <div class="dots" role="img" aria-label={t("onboarding.progress", { n: step + 1, total: STEPS })}>
      {#each Array(STEPS) as _, i (i)}
        <span class="dot" class:active={i === step}></span>
      {/each}
    </div>
    <div class="nav">
      {#if step > 0}
        <button type="button" class="button" onclick={() => go(step - 1)}>{t("onboarding.back")}</button>
      {/if}
      {#if step < STEPS - 1}
        <button type="button" class="button primary" onclick={() => go(step + 1)}>{t("onboarding.next")}</button>
      {:else}
        <button type="button" class="button primary" onclick={finish}>{t("onboarding.start")}</button>
      {/if}
    </div>
  </footer>
</div>

<style>
  :global(body) {
    background: var(--sk-color-window);
  }
  .window {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--sk-space-3);
    padding: var(--sk-space-6) var(--sk-space-8) var(--sk-space-4);
    overflow-y: auto;
  }
  h1 {
    margin: 0;
    font-size: var(--sk-font-size-title);
    font-weight: var(--sk-font-weight-semibold);
  }
  h1:focus {
    outline: none;
  }
  .lead {
    margin: 0;
    font-size: var(--sk-font-size-headline);
  }
  .privacy {
    display: flex;
    gap: var(--sk-space-2);
    margin: 0;
    color: var(--sk-color-text-secondary);
  }
  .group {
    border-radius: var(--sk-radius-lg);
    background: var(--sk-color-group);
    box-shadow: 0 0 0 0.5px var(--sk-color-separator);
    overflow: hidden;
  }
  .group-title {
    margin: 0;
    padding: var(--sk-space-2) var(--sk-space-3) 0;
    font-size: var(--sk-font-size-callout);
    font-weight: var(--sk-font-weight-semibold);
    color: var(--sk-color-text-secondary);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sk-space-4);
    min-height: 48px;
    padding: var(--sk-space-2) var(--sk-space-3);
  }
  .row + .row {
    border-top: 0.5px solid var(--sk-color-separator);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .hint {
    color: var(--sk-color-text-secondary);
    font-size: var(--sk-font-size-callout);
  }
  .ok {
    flex: none;
    color: var(--sk-color-success);
    font-weight: var(--sk-font-weight-medium);
  }
  .note {
    margin: 0;
    padding: 0 var(--sk-space-3) var(--sk-space-3);
    color: var(--sk-color-text-secondary);
    font-size: var(--sk-font-size-callout);
  }
  .try {
    display: flex;
    flex-direction: column;
    gap: var(--sk-space-2);
    padding-bottom: var(--sk-space-3);
  }
  .try > .hint,
  .try > label {
    margin: 0;
    padding: 0 var(--sk-space-3);
  }
  .field {
    margin: 0 var(--sk-space-3);
    padding: 6px var(--sk-space-2);
    border: 1px solid var(--sk-color-border);
    border-radius: var(--sk-radius-sm);
    background: var(--sk-color-field);
    -webkit-user-select: text;
    user-select: text;
  }
  .field:focus-visible,
  .field:focus {
    outline: 3px solid var(--sk-color-focus-ring);
    outline-offset: 0;
  }
  .keys {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sk-space-2);
  }
  .key {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: var(--sk-radius-md);
    background: var(--sk-color-key);
    box-shadow: var(--sk-shadow-key), 0 0 0 0.5px var(--sk-color-separator);
    font-size: var(--sk-font-size-symbol);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--sk-space-2);
    margin: 0;
    padding-left: var(--sk-space-5);
  }
  .list strong {
    font-weight: var(--sk-font-weight-semibold);
  }
  .page > .button {
    align-self: flex-start;
  }
  .footer {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    padding: var(--sk-space-3) var(--sk-space-5);
    border-top: 0.5px solid var(--sk-color-separator);
  }
  .link {
    justify-self: start;
    padding: 4px var(--sk-space-1);
    border: none;
    background: none;
    color: var(--sk-color-text-secondary);
  }
  .link:hover {
    color: var(--sk-color-text);
  }
  .dots {
    display: flex;
    gap: 6px;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--sk-color-switch-off);
  }
  .dot.active {
    background: var(--sk-color-accent);
  }
  .nav {
    display: flex;
    justify-self: end;
    gap: var(--sk-space-2);
  }
  .button {
    flex: none;
    padding: 4px var(--sk-space-3);
    border: none;
    border-radius: var(--sk-radius-sm);
    background: var(--sk-color-control);
    box-shadow: var(--sk-shadow-control);
  }
  .button:hover {
    background: var(--sk-color-control-hover);
  }
  .button:active {
    background: var(--sk-color-control-pressed);
  }
  .button.primary {
    background: var(--sk-color-accent);
    color: var(--sk-color-on-accent);
  }
  .button.primary:hover {
    background: var(--sk-color-accent-hover);
  }
</style>
