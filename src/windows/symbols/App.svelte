<script lang="ts">
  // Stage 2 placeholder for the symbols popover. The real grid, search and
  // filters arrive in stage 3; this already handles theme, language,
  // Esc to close and the paused state.
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { t, setLocale } from "../../lib/i18n/index.svelte";
  import {
    loadSettings,
    onSettingsChanged,
    getPaused,
    setPaused,
    onPausedChanged,
  } from "../../lib/settings";

  let paused = $state(false);
  let search: HTMLInputElement | undefined = $state();

  onMount(() => {
    const unlisteners: Array<() => void> = [];
    loadSettings().then((s) => setLocale(s.language));
    getPaused().then((p) => (paused = p));
    onSettingsChanged((s) => setLocale(s.language)).then((fn) => unlisteners.push(fn));
    onPausedChanged((p) => (paused = p)).then((fn) => unlisteners.push(fn));
    listen("symbols-shown", () => search?.focus()).then((fn) => unlisteners.push(fn));
    return () => unlisteners.forEach((fn) => fn());
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      invoke("hide_symbols");
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="popover">
  <input
    bind:this={search}
    class="search"
    type="search"
    placeholder={t("symbols.search")}
    aria-label={t("symbols.search")}
    spellcheck="false"
    autocomplete="off"
  />

  <p class="placeholder">{t("symbols.comingSoon")}</p>

  {#if paused}
    <div class="paused" role="status">
      <span>{t("symbols.paused")}</span>
      <button type="button" class="link" onclick={() => setPaused(false)}>
        {t("symbols.resume")}
      </button>
    </div>
  {/if}
</div>

<style>
  :global(html),
  :global(body) {
    background: transparent;
  }
  .popover {
    display: flex;
    flex-direction: column;
    gap: var(--sk-space-3);
    height: 100%;
    padding: var(--sk-space-3);
    border-radius: var(--sk-radius-xl);
    background: var(--sk-color-popover);
    box-shadow: inset 0 0 0 0.5px var(--sk-color-border);
    overflow: hidden;
  }
  .search {
    width: 100%;
    padding: 5px var(--sk-space-2);
    border: 0.5px solid var(--sk-color-border);
    border-radius: var(--sk-radius-md);
    background: var(--sk-color-field);
    -webkit-user-select: text;
    user-select: text;
  }
  .search::placeholder {
    color: var(--sk-color-text-tertiary);
  }
  .placeholder {
    flex: 1;
    display: grid;
    place-items: center;
    margin: 0;
    color: var(--sk-color-text-secondary);
    text-align: center;
  }
  .paused {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sk-space-2);
    padding: var(--sk-space-2) var(--sk-space-3);
    border-radius: var(--sk-radius-md);
    background: var(--sk-color-group);
    font-size: var(--sk-font-size-callout);
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--sk-color-accent);
    font-weight: var(--sk-font-weight-medium);
  }
</style>
