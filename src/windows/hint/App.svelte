<script lang="ts">
  // The hint pill near the cursor: "ghbdsn → привіт".
  // The window never takes focus. A click fixes the word (or copies it);
  // the window is sized to the pill so empty space does not catch clicks.
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { t, setLocale } from "../../lib/i18n/index.svelte";
  import { loadSettings, onSettingsChanged } from "../../lib/settings";

  type HintState = "hint" | "fixed" | "copied";
  interface HintView {
    id: number;
    typed: string;
    corrected: string;
    state: HintState;
  }

  let view = $state<HintView | null>(null);
  let pill = $state<HTMLElement | null>(null);
  let busy = $state(false);

  // Room around the pill for its shadow. Keep in sync with `main` padding.
  const PAD = 8;

  function reportSize() {
    if (!pill) return;
    const r = pill.getBoundingClientRect();
    invoke("hint_resize", { width: Math.ceil(r.width) + PAD * 2, height: Math.ceil(r.height) + PAD * 2 });
  }

  async function apply() {
    if (!view || view.state !== "hint" || busy) return;
    busy = true;
    try {
      await invoke("hint_apply");
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    loadSettings().then((s) => setLocale(s.language));
    const unlisten = [
      onSettingsChanged((s) => setLocale(s.language)),
      listen<HintView>("hint", (e) => (view = e.payload)),
    ];
    invoke<HintView | null>("get_hint").then((v) => {
      if (v) view = v;
    });
    return () => unlisten.forEach((p) => p.then((f) => f()));
  });

  // Re-measure whenever the pill element changes or resizes.
  $effect(() => {
    if (!pill) return;
    const observer = new ResizeObserver(reportSize);
    observer.observe(pill);
    return () => observer.disconnect();
  });
</script>

<main>
  {#if view}
    {#if view.state === "hint"}
      <button
        class="pill"
        bind:this={pill}
        onclick={apply}
        aria-label={t("hint.fix", { word: view.corrected })}
        title={t("hint.fix", { word: view.corrected })}
      >
        <span class="typed">{view.typed}</span>
        <span class="arrow" aria-hidden="true">→</span>
        <span class="corrected">{view.corrected}</span>
      </button>
    {:else}
      <div class="pill result" bind:this={pill} role="status">
        <span class="check" aria-hidden="true">{view.state === "fixed" ? "✓" : "⧉"}</span>
        {view.state === "fixed" ? t("hint.fixed") : t("hint.copied")}
      </div>
    {/if}
  {/if}
</main>

<style>
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
  }
  main {
    display: inline-block;
    padding: 8px;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: var(--sk-space-2);
    padding: 6px 12px;
    border: 1px solid var(--sk-color-border);
    border-radius: var(--sk-radius-pill);
    background: var(--sk-color-popover);
    color: var(--sk-color-text);
    box-shadow: var(--sk-shadow-popover);
    font: inherit;
    font-size: var(--sk-font-size-body);
    line-height: 1.2;
    white-space: nowrap;
    cursor: pointer;
    transition: transform var(--sk-duration-fast) var(--sk-ease);
  }
  button.pill:hover {
    background: var(--sk-color-control-hover);
  }
  button.pill:active {
    transform: scale(0.97);
  }
  .typed {
    color: var(--sk-color-text-secondary);
    text-decoration: line-through;
    text-decoration-thickness: 1px;
  }
  .arrow {
    color: var(--sk-color-text-secondary);
  }
  .corrected {
    font-weight: var(--sk-font-weight-semibold);
    color: var(--sk-color-accent);
  }
  .result {
    cursor: default;
  }
  .check {
    color: var(--sk-color-accent);
  }
</style>
