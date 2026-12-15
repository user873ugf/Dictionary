<script lang="ts">
  // Popup que abre perto do cursor quando um atalho dispara.
  // Fase 1: mostra o texto capturado. Tradução e verbete chegam nas fases 4 e 5.
  import { listen } from "@tauri-apps/api/event";
  import { getLastCapture, hidePopup, openMain, type CaptureResult } from "./lib/api";
  import { methodLabel, queryKindLabel } from "./lib/format";

  let capture = $state<CaptureResult | null>(null);

  function accept(next: CaptureResult) {
    if (!capture || next.id >= capture.id) capture = next;
  }

  $effect(() => {
    getLastCapture().then((c) => c && accept(c));
    const unlisten = listen<CaptureResult>("capture", (e) => accept(e.payload));
    return () => void unlisten.then((f) => f());
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") void hidePopup();
  }

  const title = $derived(capture?.action === "dictionary" ? "Dicionário" : "Traduzir");
</script>

<svelte:window {onkeydown} />

<div class="popup">
  <header data-tauri-drag-region>
    <span class="title" data-tauri-drag-region>{title}</span>
    <div class="buttons">
      <button type="button" title="Configurações" onclick={() => openMain("settings")}>⚙</button>
      <button type="button" title="Fechar (Esc)" onclick={() => hidePopup()}>✕</button>
    </div>
  </header>

  <main>
    {#if capture?.text}
      <blockquote>{capture.text}</blockquote>
      {#if capture.truncated}
        <p class="note">Seleção muito longa: só o começo foi lido.</p>
      {/if}
    {:else if capture}
      <p class="empty">Nenhum texto selecionado.</p>
      <p class="note">
        Selecione um texto e aperte o atalho de novo. Se o texto estava selecionado, este programa
        não deixou ler a seleção.
      </p>
      {#if capture.error}
        <p class="error">{capture.error}</p>
      {/if}
    {:else}
      <p class="note">Aguardando um atalho…</p>
    {/if}
  </main>

  {#if capture?.text}
    <footer>
      <span class="badge">{queryKindLabel(capture.kind)}</span>
      <span class="meta">{methodLabel(capture.method)} · {capture.elapsed_ms} ms</span>
    </footer>
  {/if}
</div>

<style>
  :global(html[data-window="popup"]),
  :global(html[data-window="popup"] body) {
    height: 100%;
    overflow: hidden;
  }
  :global(html[data-window="popup"] #app) {
    height: 100%;
  }
  .popup {
    height: 100%;
    display: flex;
    flex-direction: column;
    border: 1px solid color-mix(in srgb, currentColor 18%, transparent);
    font-size: 0.95rem;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.4rem 0.5rem 0.4rem 0.9rem;
    border-bottom: 1px solid color-mix(in srgb, currentColor 10%, transparent);
    user-select: none;
    cursor: default;
  }
  .title {
    font-weight: 600;
  }
  .buttons button {
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    width: 1.9rem;
    height: 1.9rem;
    border-radius: 6px;
    cursor: pointer;
    opacity: 0.7;
  }
  .buttons button:hover {
    opacity: 1;
    background: color-mix(in srgb, currentColor 10%, transparent);
  }
  main {
    flex: 1;
    overflow: auto;
    padding: 0.75rem 0.9rem;
  }
  blockquote {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 1.05rem;
    line-height: 1.5;
    user-select: text;
  }
  .empty {
    margin: 0 0 0.4rem;
    font-weight: 600;
  }
  .note {
    margin: 0.4rem 0 0;
    opacity: 0.7;
    font-size: 0.9rem;
  }
  .error {
    color: #c62828;
    font-size: 0.85rem;
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.45rem 0.9rem;
    border-top: 1px solid color-mix(in srgb, currentColor 10%, transparent);
    font-size: 0.8rem;
  }
  .badge {
    padding: 0.1rem 0.5rem;
    border-radius: 999px;
    background: color-mix(in srgb, #2f6fde 18%, transparent);
  }
  .meta {
    opacity: 0.6;
  }
</style>
