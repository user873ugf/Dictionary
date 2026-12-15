<script lang="ts">
  // Campo que grava um atalho: clique, pressione a combinação, pronto.
  import { setShortcutsPaused } from "../api";
  import { formatShortcut } from "../format";
  import { acceleratorFromEvent, modifiersPreview } from "../shortcut";

  interface Props {
    label: string;
    value: string;
    os: string;
    invalid?: boolean;
    onchange?: (value: string) => void;
  }

  let { label, value, os, invalid = false, onchange }: Props = $props();

  let recording = $state(false);
  let preview = $state("");
  let button: HTMLButtonElement | undefined = $state();

  function start() {
    recording = true;
    preview = "";
    // Desliga os atalhos globais para que a combinação chegue aqui.
    void setShortcutsPaused(true);
    button?.focus();
  }

  function stop() {
    if (!recording) return;
    recording = false;
    preview = "";
    void setShortcutsPaused(false);
  }

  function onkeydown(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    const noMods = !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
    if (e.code === "Escape" && noMods) {
      stop();
      return;
    }
    const accelerator = acceleratorFromEvent(e, os);
    if (accelerator === null) {
      preview = modifiersPreview(e, os);
      return;
    }
    stop();
    onchange?.(accelerator);
  }

  function onkeyup(e: KeyboardEvent) {
    if (recording) preview = modifiersPreview(e, os);
  }
</script>

<div class="row">
  <span class="label">{label}</span>
  <button
    bind:this={button}
    type="button"
    class:recording
    class:invalid
    onclick={() => (recording ? stop() : start())}
    {onkeydown}
    {onkeyup}
    onblur={stop}
    aria-label={`${label}: ${formatShortcut(value, os)}. Clique para trocar.`}
  >
    {#if recording}
      {preview || "Pressione a combinação… (Esc cancela)"}
    {:else}
      <kbd>{formatShortcut(value, os)}</kbd>
      <span class="hint">trocar</span>
    {/if}
  </button>
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: 11rem 1fr;
    align-items: center;
    gap: 1rem;
  }
  .label {
    opacity: 0.8;
  }
  button {
    font: inherit;
    color: inherit;
    text-align: left;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    min-height: 2.5rem;
    padding: 0.4rem 0.75rem;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    background: transparent;
    cursor: pointer;
  }
  button.recording {
    border-color: #2f6fde;
    box-shadow: 0 0 0 3px color-mix(in srgb, #2f6fde 30%, transparent);
  }
  button.invalid:not(.recording) {
    border-color: #c62828;
  }
  kbd {
    font-family: ui-monospace, monospace;
    font-size: 0.95em;
  }
  .hint {
    font-size: 0.85em;
    opacity: 0.6;
  }
</style>
