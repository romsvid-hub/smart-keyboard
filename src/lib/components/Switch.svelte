<script lang="ts">
  // macOS-style toggle. Accessible as role="switch".
  interface Props {
    checked: boolean;
    onchange: (checked: boolean) => void;
    /** id of the element that names this switch */
    labelledby?: string;
    describedby?: string;
    disabled?: boolean;
  }
  let { checked, onchange, labelledby, describedby, disabled = false }: Props = $props();
</script>

<button
  type="button"
  role="switch"
  class="switch"
  aria-checked={checked}
  aria-labelledby={labelledby}
  aria-describedby={describedby}
  {disabled}
  onclick={() => onchange(!checked)}
>
  <span class="knob" aria-hidden="true"></span>
</button>

<style>
  .switch {
    position: relative;
    flex: none;
    width: 32px;
    height: 18px;
    padding: 0;
    border: none;
    border-radius: var(--sk-radius-pill);
    background: var(--sk-color-switch-off);
    transition: background var(--sk-duration-base) var(--sk-ease);
  }
  .switch[aria-checked="true"] {
    background: var(--sk-color-accent);
  }
  .switch:disabled {
    opacity: 0.45;
  }
  .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--sk-color-switch-knob);
    box-shadow: var(--sk-shadow-knob);
    transition: transform var(--sk-duration-base) var(--sk-ease);
  }
  .switch[aria-checked="true"] .knob {
    transform: translateX(14px);
  }
</style>
