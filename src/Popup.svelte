<script lang="ts">
  // Popup que abre perto do cursor quando um atalho dispara (fase 6).
  // Mostra o texto selecionado nas abas Tradução e Dicionário: o atalho de
  // tradução abre na primeira e o do dicionário na segunda. A caixa no topo
  // permite digitar outra consulta (útil quando o programa não deixa ler a
  // seleção), e o ← volta à consulta anterior depois de clicar numa palavra.
  import { listen } from "@tauri-apps/api/event";
  import {
    classifyQuery,
    getLastCapture,
    hidePopup,
    openMain,
    openSearch,
    type Action,
    type CaptureResult,
  } from "./lib/api";
  import QueryView, { type Tab, type Timing } from "./lib/components/QueryView.svelte";
  import { formatMicros, formatMillis, methodLabel } from "./lib/format";
  import { library } from "./lib/library.svelte";
  import { ShownRecorder } from "./lib/history";

  interface Shown {
    text: string;
    kind: "lookup" | "sentence";
    tab: Tab;
  }

  let capture = $state<CaptureResult | null>(null);
  let shown = $state<Shown | null>(null);
  let back = $state<Shown[]>([]);
  let input = $state("");
  let timing = $state<Timing>({ searchUs: null, translateMs: null });
  let inputEl = $state<HTMLInputElement | null>(null);
  let mainEl = $state<HTMLElement | null>(null);
  let view = $state<QueryView | null>(null);

  library.start();

  const tabFor = (action: Action): Tab => (action === "dictionary" ? "dictionary" : "translation");

  // Histórico: grava o que está na tela, uma vez por aba (Tradução/Dicionário).
  const recorder = new ShownRecorder("popup");
  $effect(() => {
    if (shown) recorder.record(shown.text, shown.kind, shown.tab);
  });

  function show(next: Shown, remember: boolean) {
    if (remember && shown) back = [...back, { ...shown }];
    shown = next;
    input = next.text;
    mainEl?.scrollTo(0, 0);
    recorder.reset();
  }

  function accept(next: CaptureResult) {
    if (capture && next.id < capture.id) return;
    capture = next;
    back = [];
    if (next.text && next.kind !== "empty") {
      show({ text: next.text, kind: next.kind, tab: tabFor(next.action) }, false);
    } else {
      shown = null;
      input = "";
      // Nada selecionado: dá para digitar a consulta direto.
      queueMicrotask(() => inputEl?.focus());
    }
  }

  function onword(word: string, tab: Tab) {
    show({ text: word, kind: "lookup", tab }, true);
  }

  async function onsubmit(e: SubmitEvent) {
    e.preventDefault();
    const text = input.trim();
    if (!text || text === shown?.text) return;
    const kind = await classifyQuery(text);
    if (kind === "empty") return;
    show({ text, kind, tab: shown?.tab ?? tabFor(capture?.action ?? "translate") }, true);
    inputEl?.blur();
  }

  function goBack() {
    const prev = back[back.length - 1];
    if (!prev) return;
    back = back.slice(0, -1);
    recorder.mark(prev.text, prev.kind, prev.tab);
    shown = prev;
    input = prev.text;
  }

  $effect(() => {
    getLastCapture().then((c) => c && accept(c));
    const unlisten = listen<CaptureResult>("capture", (e) => accept(e.payload));
    return () => void unlisten.then((f) => f());
  });

  function onkeydown(e: KeyboardEvent) {
    const typing = e.target instanceof HTMLInputElement;
    if (e.key === "Escape") {
      e.preventDefault();
      if (typing && shown && input !== shown.text) {
        input = shown.text;
        inputEl?.blur();
      } else void hidePopup();
      return;
    }
    if (e.altKey && e.key === "ArrowLeft") {
      e.preventDefault();
      goBack();
      return;
    }
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const key = e.key.toLowerCase();
    if (key === "l" || key === "f") {
      e.preventDefault();
      inputEl?.select();
    } else if (!shown) {
      return;
    } else if (key === "1" || key === "2") {
      e.preventDefault();
      shown.tab = key === "1" ? "translation" : "dictionary";
    } else if (key === "d") {
      e.preventDefault();
      view?.toggleFavorite();
    } else if (key === "p") {
      e.preventDefault();
      view?.speakNow();
    } else if (key === "o") {
      e.preventDefault();
      void openSearch(shown.text);
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="popup">
  <header data-tauri-drag-region>
    <button
      type="button"
      class="icon"
      title="Voltar (Alt+←)"
      aria-label="Voltar"
      disabled={back.length === 0}
      onclick={goBack}>←</button
    >
    <form class="search" {onsubmit}>
      <input
        bind:this={inputEl}
        bind:value={input}
        placeholder="Digite uma palavra ou frase"
        aria-label="Consulta"
        autocomplete="off"
        spellcheck="false"
        onfocus={(e) => e.currentTarget.select()}
      />
    </form>
    <div class="buttons" data-tauri-drag-region>
      <button
        type="button"
        class="icon"
        title="Abrir na janela principal (Ctrl+O)"
        aria-label="Abrir na janela principal"
        onclick={() => (shown ? openSearch(shown.text) : openMain("home"))}>⤢</button
      >
      <button
        type="button"
        class="icon"
        title="Configurações"
        aria-label="Configurações"
        onclick={() => openMain("settings")}>⚙</button
      >
      <button
        type="button"
        class="icon"
        title="Fechar (Esc)"
        aria-label="Fechar"
        onclick={() => hidePopup()}>✕</button
      >
    </div>
  </header>

  <main bind:this={mainEl}>
    {#if shown}
      <QueryView
        bind:this={view}
        bind:tab={shown.tab}
        bind:timing
        text={shown.text}
        kind={shown.kind}
        compact
        {onword}
      />
      {#if capture?.truncated && shown.text === capture.text}
        <p class="note">Seleção muito longa: só o começo foi lido.</p>
      {/if}
    {:else if capture}
      <p class="empty">Nenhum texto selecionado.</p>
      <p class="note">
        Digite a consulta acima, ou selecione um texto e aperte o atalho de novo. Se o texto estava
        selecionado, este programa não deixou ler a seleção.
      </p>
      {#if capture.error}
        <p class="error">{capture.error}</p>
      {/if}
    {:else}
      <p class="note">Aguardando um atalho…</p>
    {/if}
  </main>

  {#if shown}
    <footer>
      <span class="meta">
        {[
          capture?.text && shown.text === capture.text
            ? `${methodLabel(capture.method)} · ${capture.elapsed_ms} ms`
            : null,
          timing.searchUs != null ? `busca ${formatMicros(timing.searchUs)}` : null,
          timing.translateMs != null ? `tradução ${formatMillis(timing.translateMs)}` : null,
        ]
          .filter(Boolean)
          .join(" · ")}
      </span>
      <span class="keys">Ctrl+P ouvir · Ctrl+D favorito</span>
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
    gap: 0.25rem;
    padding: 0.35rem 0.4rem;
    border-bottom: 1px solid color-mix(in srgb, currentColor 10%, transparent);
    user-select: none;
    cursor: default;
  }
  .search {
    flex: 1;
    min-width: 0;
  }
  .search input {
    width: 100%;
    font: inherit;
    font-weight: 600;
    color: inherit;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 6px;
    padding: 0.25rem 0.45rem;
  }
  .search input:hover {
    border-color: color-mix(in srgb, currentColor 15%, transparent);
  }
  .search input:focus {
    outline: none;
    border-color: #2f6fde;
    background: color-mix(in srgb, currentColor 4%, transparent);
  }
  .buttons {
    display: flex;
  }
  .icon {
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    width: 1.9rem;
    height: 1.9rem;
    flex: none;
    border-radius: 6px;
    cursor: pointer;
    opacity: 0.7;
  }
  .icon:hover:not(:disabled) {
    opacity: 1;
    background: color-mix(in srgb, currentColor 10%, transparent);
  }
  .icon:disabled {
    opacity: 0.25;
    cursor: default;
  }
  main {
    flex: 1;
    overflow: auto;
    padding: 0.7rem 0.9rem;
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
    padding: 0.4rem 0.9rem;
    border-top: 1px solid color-mix(in srgb, currentColor 10%, transparent);
    font-size: 0.75rem;
    opacity: 0.6;
  }
  .keys {
    white-space: nowrap;
  }
</style>
