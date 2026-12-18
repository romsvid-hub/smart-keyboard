<script lang="ts">
  // Symbols popover: search, category chips, a keyboard-style grid,
  // tooltip with the symbol name and a short "Copied" / "Pasted" toast.
  import { onMount, tick } from "svelte";
  import { t, setLocale, getLocale } from "../../lib/i18n/index.svelte";
  import {
    loadSettings,
    onSettingsChanged,
    getPaused,
    setPaused,
    onPausedChanged,
    type SymbolAction,
  } from "../../lib/settings";
  import { categories, symbols, index } from "../../lib/symbols/data";
  import {
    search,
    inCategory,
    recentEntries,
    codePoints,
    type CategoryId,
    type SymbolEntry,
  } from "../../lib/symbols/search";
  import {
    getRecent,
    copySymbol,
    pasteSymbol,
    pasteAvailable,
    openAccessibilitySettings,
    hideSymbols,
    onRecentChanged,
    onSymbolsShown,
  } from "../../lib/symbols/api";

  type Filter = "all" | "recent" | CategoryId;
  interface Section {
    id: string;
    title: string;
    entries: SymbolEntry[];
  }
  interface Toast {
    text: string;
    action?: { label: string; run: () => void };
  }

  let query = $state("");
  let filter = $state<Filter>("all");
  let recent = $state<string[]>([]);
  let symbolAction = $state<SymbolAction>("copy");
  let paused = $state(false);
  let focusKey = $state<string | null>(null);
  let tip = $state<{ name: string; code: string; x: number; y: number; below: boolean } | null>(null);
  let toast = $state<Toast | null>(null);

  let searchInput: HTMLInputElement | undefined = $state();
  let grid: HTMLDivElement | undefined = $state();
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let tipTimer: ReturnType<typeof setTimeout> | undefined;

  const name = (s: SymbolEntry) => (getLocale() === "en" ? s.en : s.uk);
  const categoryName = (id: CategoryId) => {
    const c = categories.find((c) => c.id === id)!;
    return getLocale() === "en" ? c.en : c.uk;
  };
  const recentList = $derived(recentEntries(symbols, recent));

  const sections = $derived.by<Section[]>(() => {
    const q = query.trim();
    if (q) {
      let results = search(index, q);
      if (filter === "recent") results = results.filter((s) => recent.includes(s.char));
      else if (filter !== "all") results = results.filter((s) => s.categories.includes(filter as CategoryId));
      return [{ id: "results", title: t("symbols.results"), entries: results }];
    }
    if (filter === "recent") return [{ id: "recent", title: t("symbols.recent"), entries: recentList }];
    if (filter !== "all") {
      return [{ id: filter, title: categoryName(filter), entries: inCategory(symbols, filter) }];
    }
    const all: Section[] = categories.map((c) => ({
      id: c.id,
      title: categoryName(c.id),
      entries: inCategory(symbols, c.id),
    }));
    return recentList.length ? [{ id: "recent", title: t("symbols.recent"), entries: recentList }, ...all] : all;
  });

  const keyId = (section: Section, s: SymbolEntry) => `${section.id}:${s.char}`;
  const firstKey = $derived.by(() => {
    const s = sections.find((s) => s.entries.length);
    return s ? keyId(s, s.entries[0]) : null;
  });
  // Roving tabindex: exactly one key is reachable with Tab.
  const tabKey = $derived.by(() => {
    if (focusKey && sections.some((s) => s.entries.some((e) => keyId(s, e) === focusKey))) return focusKey;
    return firstKey;
  });

  onMount(() => {
    const unlisten: Array<() => void> = [];
    const keep = (p: Promise<() => void>) => p.then((fn) => unlisten.push(fn));
    loadSettings().then((s) => {
      setLocale(s.language);
      symbolAction = s.symbolAction;
    });
    getPaused().then((p) => (paused = p));
    getRecent().then((r) => (recent = r));
    keep(
      onSettingsChanged((s) => {
        setLocale(s.language);
        symbolAction = s.symbolAction;
      }),
    );
    keep(onPausedChanged((p) => (paused = p)));
    keep(onRecentChanged((r) => (recent = r)));
    keep(
      onSymbolsShown(() => {
        tip = null;
        searchInput?.focus();
        searchInput?.select();
      }),
    );
    return () => unlisten.forEach((fn) => fn());
  });

  // ---------- actions ----------

  function showToast(next: Toast, ms = 1400) {
    clearTimeout(toastTimer);
    toast = next;
    toastTimer = setTimeout(() => (toast = null), next.action ? 4000 : ms);
  }

  const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

  async function choose(entry: SymbolEntry) {
    tip = null;
    try {
      if (symbolAction === "paste") {
        const available = await pasteAvailable();
        if (available.permission && available.target) {
          // Flash "Pasted" before the popover closes and focus moves back.
          showToast({ text: t("symbols.toast.pasted") });
          await wait(250);
          const result = await pasteSymbol(entry.char);
          recent = result.recent;
          if (result.outcome !== "pasted") showToast({ text: t("symbols.toast.copied") });
          return;
        }
        const result = await copySymbol(entry.char);
        recent = result.recent;
        if (!available.permission) {
          showToast({
            text: t("symbols.toast.needsPermission"),
            action: { label: t("symbols.toast.openSettings"), run: () => openAccessibilitySettings() },
          });
        } else {
          showToast({ text: t("symbols.toast.copied") });
        }
        return;
      }
      const result = await copySymbol(entry.char);
      recent = result.recent;
      showToast({ text: t("symbols.toast.copied") });
    } catch {
      showToast({ text: t("symbols.toast.error") });
    }
  }

  // ---------- tooltip ----------

  function showTip(el: HTMLElement, entry: SymbolEntry, delay: number) {
    clearTimeout(tipTimer);
    tipTimer = setTimeout(() => {
      const r = el.getBoundingClientRect();
      const below = r.top < 64;
      tip = {
        name: name(entry),
        code: codePoints(entry.char),
        x: r.left + r.width / 2,
        y: below ? r.bottom + 6 : r.top - 6,
        below,
      };
    }, delay);
  }

  function hideTip() {
    clearTimeout(tipTimer);
    tip = null;
  }

  // ---------- keyboard navigation ----------

  function keys(): HTMLButtonElement[] {
    return grid ? [...grid.querySelectorAll<HTMLButtonElement>("button.key")] : [];
  }

  function focusButton(el: HTMLButtonElement | undefined) {
    if (!el) return;
    focusKey = el.dataset.key ?? null;
    el.focus();
    el.scrollIntoView({ block: "nearest" });
  }

  /** Arrow keys move by position on screen, also across sections. */
  function move(from: HTMLButtonElement, dir: "left" | "right" | "up" | "down") {
    const all = keys();
    const i = all.indexOf(from);
    if (dir === "left") return focusButton(all[i - 1]);
    if (dir === "right") return focusButton(all[i + 1]);

    const r = from.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const candidates = all
      .map((el) => ({ el, rect: el.getBoundingClientRect() }))
      .filter(({ rect }) => (dir === "up" ? rect.top < r.top - 4 : rect.top > r.top + 4));
    if (!candidates.length) {
      if (dir === "up") searchInput?.focus();
      return;
    }
    const rowTop =
      dir === "up"
        ? Math.max(...candidates.map((c) => c.rect.top))
        : Math.min(...candidates.map((c) => c.rect.top));
    const row = candidates.filter((c) => Math.abs(c.rect.top - rowTop) < 4);
    row.sort(
      (a, b) =>
        Math.abs(a.rect.left + a.rect.width / 2 - cx) - Math.abs(b.rect.left + b.rect.width / 2 - cx),
    );
    focusButton(row[0].el);
  }

  function onKeyKeydown(event: KeyboardEvent) {
    const el = event.currentTarget as HTMLButtonElement;
    const dirs: Record<string, "left" | "right" | "up" | "down"> = {
      ArrowLeft: "left",
      ArrowRight: "right",
      ArrowUp: "up",
      ArrowDown: "down",
    };
    if (dirs[event.key]) {
      event.preventDefault();
      hideTip();
      move(el, dirs[event.key]);
      return;
    }
    // Typing a letter while on the grid goes back to search.
    if (event.key.length === 1 && event.key !== " " && !event.metaKey && !event.ctrlKey && !event.altKey) {
      searchInput?.focus();
    }
  }

  function onSearchKeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      focusButton(keys()[0]);
    } else if (event.key === "Enter") {
      // Enter picks the best match.
      const first = sections.find((s) => s.entries.length)?.entries[0];
      if (first && query.trim()) {
        event.preventDefault();
        choose(first);
      }
    }
  }

  function onWindowKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    if (tip) hideTip();
    if (query) {
      query = "";
      searchInput?.focus();
    } else {
      hideSymbols();
    }
  }

  async function selectFilter(next: Filter) {
    filter = filter === next && next !== "all" ? "all" : next;
    hideTip();
    await tick();
    grid?.scrollTo({ top: 0 });
  }

  const chips = $derived<Array<{ id: Filter; label: string }>>([
    { id: "all", label: t("symbols.all") },
    { id: "recent", label: t("symbols.recent") },
    ...categories.map((c) => ({ id: c.id as Filter, label: getLocale() === "en" ? c.en : c.uk })),
  ]);

  const isWide = (s: SymbolEntry) => [...(s.display ?? s.char)].length > 1;
</script>

<svelte:window onkeydown={onWindowKeydown} onblur={hideTip} />

<div class="popover">
  <header class="top">
    <div class="search">
      <svg class="search-icon" viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
        <circle cx="7" cy="7" r="5" fill="none" stroke="currentColor" stroke-width="1.6" />
        <path d="M11 11l3.5 3.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
      </svg>
      <input
        bind:this={searchInput}
        bind:value={query}
        type="text"
        role="searchbox"
        placeholder={t("symbols.search")}
        aria-label={t("symbols.search")}
        aria-controls="symbol-grid"
        spellcheck="false"
        autocomplete="off"
        onkeydown={onSearchKeydown}
      />
      {#if query}
        <button
          type="button"
          class="clear"
          aria-label={t("symbols.clearSearch")}
          onclick={() => {
            query = "";
            searchInput?.focus();
          }}
        >
          <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
            <circle cx="8" cy="8" r="7" fill="currentColor" />
            <path d="M5.5 5.5l5 5M10.5 5.5l-5 5" stroke="var(--sk-color-field)" stroke-width="1.5" stroke-linecap="round" />
          </svg>
        </button>
      {/if}
    </div>

    <div class="chips" role="group" aria-label={t("symbols.filters")}>
      {#each chips as chip (chip.id)}
        <button
          type="button"
          class="chip"
          aria-pressed={filter === chip.id}
          onclick={() => selectFilter(chip.id)}
        >
          {chip.label}
        </button>
      {/each}
    </div>
  </header>

  <div class="grid-scroll" id="symbol-grid" bind:this={grid} onscroll={hideTip}>
    {#each sections as section (section.id)}
      {#if section.entries.length}
        <section aria-labelledby="h-{section.id}">
          <h2 id="h-{section.id}" class="section-title">{section.title}</h2>
          <div class="keys">
            {#each section.entries as entry (entry.char)}
              {@const id = keyId(section, entry)}
              <button
                type="button"
                class="key"
                class:wide={isWide(entry)}
                data-key={id}
                tabindex={tabKey === id ? 0 : -1}
                aria-label={name(entry)}
                onclick={() => choose(entry)}
                onkeydown={onKeyKeydown}
                onfocus={(e) => {
                  focusKey = id;
                  showTip(e.currentTarget, entry, 0);
                }}
                onblur={hideTip}
                onmouseenter={(e) => showTip(e.currentTarget, entry, 350)}
                onmouseleave={hideTip}
              >
                <span aria-hidden="true">{entry.display ?? entry.char}</span>
              </button>
            {/each}
          </div>
        </section>
      {:else if section.id === "recent"}
        <p class="empty">{t("symbols.recentEmpty")}</p>
      {:else if section.id === "results"}
        <p class="empty">{t("symbols.noResults", { query: query.trim() })}</p>
      {/if}
    {/each}
  </div>

  {#if paused}
    <div class="paused" role="status">
      <span>{t("symbols.paused")}</span>
      <button type="button" class="link" onclick={() => setPaused(false)}>
        {t("symbols.resume")}
      </button>
    </div>
  {/if}

  {#if tip}
    <div
      class="tooltip"
      class:below={tip.below}
      style:left="{tip.x}px"
      style:top="{tip.y}px"
      aria-hidden="true"
    >
      <span class="tip-name">{tip.name}</span>
      <span class="tip-code">{tip.code}</span>
    </div>
  {/if}

  <div class="toast-region" role="status" aria-live="polite">
    {#if toast}
      <div class="toast">
        <span>{toast.text}</span>
        {#if toast.action}
          <button type="button" class="toast-action" onclick={toast.action.run}>
            {toast.action.label}
          </button>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
  }
  .popover {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
    border-radius: var(--sk-radius-xl);
    background: var(--sk-color-popover);
    box-shadow: inset 0 0 0 0.5px var(--sk-color-border);
    overflow: hidden;
  }

  /* ---------- header ---------- */
  .top {
    display: flex;
    flex-direction: column;
    gap: var(--sk-space-2);
    padding: var(--sk-space-3) var(--sk-space-3) var(--sk-space-2);
    border-bottom: 0.5px solid var(--sk-color-separator);
  }
  .search {
    position: relative;
    display: flex;
    align-items: center;
  }
  .search-icon {
    position: absolute;
    left: 9px;
    color: var(--sk-color-text-secondary);
    pointer-events: none;
  }
  .search input {
    width: 100%;
    padding: 6px 30px 6px 28px;
    border: 0.5px solid var(--sk-color-border);
    border-radius: var(--sk-radius-md);
    background: var(--sk-color-field);
    -webkit-user-select: text;
    user-select: text;
  }
  .search input::placeholder {
    color: var(--sk-color-text-tertiary);
  }
  .clear {
    position: absolute;
    right: 6px;
    display: grid;
    place-items: center;
    padding: 2px;
    border: none;
    border-radius: 50%;
    background: none;
    color: var(--sk-color-text-tertiary);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sk-space-1);
  }
  .chip {
    padding: 3px var(--sk-space-2);
    border: none;
    border-radius: var(--sk-radius-pill);
    background: var(--sk-color-switch-off);
    font-size: var(--sk-font-size-caption);
    font-weight: var(--sk-font-weight-medium);
    white-space: nowrap;
    transition: background var(--sk-duration-fast) var(--sk-ease);
  }
  .chip:hover:not([aria-pressed="true"]) {
    background: var(--sk-color-control-hover);
  }
  .chip[aria-pressed="true"] {
    background: var(--sk-color-accent);
    color: var(--sk-color-on-accent);
  }

  /* ---------- grid ---------- */
  .grid-scroll {
    flex: 1;
    overflow-y: auto;
    padding: var(--sk-space-1) var(--sk-space-3) var(--sk-space-4);
    scrollbar-width: thin;
  }
  .section-title {
    position: sticky;
    top: 0;
    z-index: 1;
    margin: 0;
    padding: var(--sk-space-2) 2px 6px;
    background: var(--sk-color-popover);
    color: var(--sk-color-text-secondary);
    font-size: var(--sk-font-size-caption);
    font-weight: var(--sk-font-weight-semibold);
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .keys {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 6px;
    padding-bottom: var(--sk-space-1);
  }
  /* Keycap in the spirit of the Apple keyboard. */
  .key {
    display: grid;
    place-items: center;
    height: 44px;
    padding: 0;
    border: none;
    border-radius: var(--sk-radius-sm);
    background: var(--sk-color-key);
    box-shadow: var(--sk-shadow-key), 0 0 0 0.5px var(--sk-color-separator);
    font-size: var(--sk-font-size-symbol);
    line-height: 1;
    transition:
      transform var(--sk-duration-fast) var(--sk-ease),
      background var(--sk-duration-fast) var(--sk-ease);
  }
  .key.wide {
    font-size: 17px;
  }
  .key:hover {
    background: var(--sk-color-control-hover);
  }
  .key:active {
    transform: translateY(1px);
    box-shadow: 0 0 0 0.5px var(--sk-color-separator);
    background: var(--sk-color-control-pressed);
  }
  .key:focus-visible {
    outline-offset: 2px;
  }

  .empty {
    margin: var(--sk-space-6) var(--sk-space-4);
    color: var(--sk-color-text-secondary);
    text-align: center;
  }

  /* ---------- paused bar ---------- */
  .paused {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sk-space-2);
    padding: var(--sk-space-2) var(--sk-space-3);
    border-top: 0.5px solid var(--sk-color-separator);
    font-size: var(--sk-font-size-callout);
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--sk-color-accent);
    font-weight: var(--sk-font-weight-medium);
  }

  /* ---------- tooltip ---------- */
  .tooltip {
    position: fixed;
    z-index: 10;
    display: flex;
    flex-direction: column;
    align-items: center;
    max-width: 240px;
    padding: 4px 8px;
    border-radius: var(--sk-radius-sm);
    background: var(--sk-color-toast);
    color: var(--sk-color-on-toast);
    font-size: var(--sk-font-size-callout);
    text-align: center;
    transform: translate(-50%, -100%);
    pointer-events: none;
    white-space: nowrap;
  }
  .tooltip.below {
    transform: translate(-50%, 0);
  }
  .tip-code {
    opacity: 0.65;
    font-family: var(--sk-font-family-mono);
    font-size: 10px;
  }

  /* ---------- toast ---------- */
  .toast-region {
    position: absolute;
    left: 0;
    right: 0;
    bottom: var(--sk-space-4);
    display: flex;
    justify-content: center;
    pointer-events: none;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: var(--sk-space-3);
    max-width: calc(100% - 32px);
    padding: 6px 14px;
    border-radius: var(--sk-radius-pill);
    background: var(--sk-color-toast);
    color: var(--sk-color-on-toast);
    box-shadow: var(--sk-shadow-popover);
    font-weight: var(--sk-font-weight-medium);
    pointer-events: auto;
    animation: toast-in var(--sk-duration-base) var(--sk-ease);
  }
  .toast-action {
    padding: 0;
    border: none;
    background: none;
    color: inherit;
    font-weight: var(--sk-font-weight-semibold);
    text-decoration: underline;
  }
  @keyframes toast-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
</style>
