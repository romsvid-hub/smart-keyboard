<script lang="ts" generics="T extends string">
  // macOS-style segmented control, exposed as a radio group.
  // Arrow keys move the selection; only the selected segment is in the tab order.
  interface Option {
    value: T;
    label: string;
  }
  interface Props {
    value: T;
    options: Option[];
    onchange: (value: T) => void;
    labelledby?: string;
    describedby?: string;
  }
  let { value, options, onchange, labelledby, describedby }: Props = $props();

  let buttons: HTMLButtonElement[] = $state([]);

  function onkeydown(event: KeyboardEvent, index: number) {
    const delta =
      event.key === "ArrowRight" || event.key === "ArrowDown"
        ? 1
        : event.key === "ArrowLeft" || event.key === "ArrowUp"
          ? -1
          : 0;
    if (!delta) return;
    event.preventDefault();
    const next = (index + delta + options.length) % options.length;
    onchange(options[next].value);
    buttons[next]?.focus();
  }
</script>

<div class="segmented" role="radiogroup" aria-labelledby={labelledby} aria-describedby={describedby}>
  {#each options as option, i (option.value)}
    <button
      bind:this={buttons[i]}
      type="button"
      role="radio"
      class="segment"
      aria-checked={option.value === value}
      tabindex={option.value === value ? 0 : -1}
      onclick={() => onchange(option.value)}
      onkeydown={(e) => onkeydown(e, i)}
    >
      {option.label}
    </button>
  {/each}
</div>

<style>
  .segmented {
    display: inline-flex;
    padding: 2px;
    gap: 2px;
    border-radius: var(--sk-radius-md);
    background: var(--sk-color-switch-off);
  }
  .segment {
    min-width: 72px;
    padding: 3px var(--sk-space-3);
    border: none;
    border-radius: var(--sk-radius-sm);
    background: transparent;
    font-size: var(--sk-font-size-callout);
    white-space: nowrap;
    transition: background var(--sk-duration-fast) var(--sk-ease);
  }
  .segment:hover:not([aria-checked="true"]) {
    background: var(--sk-color-control-hover);
  }
  .segment[aria-checked="true"] {
    background: var(--sk-color-control);
    box-shadow: var(--sk-shadow-control);
    font-weight: var(--sk-font-weight-medium);
  }
</style>
