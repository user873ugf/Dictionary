<script lang="ts">
  // Popup que abre perto do cursor quando um atalho dispara.
  // Palavras e expressões curtas: o atalho de tradução mostra o verbete
  // bilíngue EN→PT (fase 4), com a definição em inglês numa aba ao lado; o
  // do dicionário mostra o verbete monolíngue (fase 3). Frases, no atalho
  // de tradução, vão para o tradutor offline (fase 5); palavras que o
  // dicionário bilíngue não tem (uma palavra em português, por exemplo)
  // também ganham a tradução automática acima da definição.
  import { listen } from "@tauri-apps/api/event";
  import {
    getLastCapture,
    hidePopup,
    lookup,
    openMain,
    translateText,
    translateWord,
    type CaptureResult,
    type Language,
    type LookupResponse,
    type TranslateTextResponse,
    type TranslateWordResponse,
  } from "./lib/api";
  import BilingualView from "./lib/components/BilingualView.svelte";
  import LookupView from "./lib/components/LookupView.svelte";
  import TranslationView from "./lib/components/TranslationView.svelte";
  import { formatMicros, formatMillis, methodLabel, queryKindLabel } from "./lib/format";

  let capture = $state<CaptureResult | null>(null);
  let result = $state<LookupResponse | null>(null);
  /** Verbete bilíngue (só no atalho de tradução). */
  let bilingual = $state<TranslateWordResponse | null>(null);
  /** Aba mostrada no atalho de tradução. */
  let tab = $state<"bilingual" | "dictionary">("bilingual");
  let lookupError = $state<string | null>(null);
  let searching = $state(false);
  /** Palavra mostrada agora (muda ao clicar numa sugestão ou sinônimo). */
  let shown = $state<string | null>(null);
  let main = $state<HTMLElement | null>(null);
  /** Tradução automática (frases e palavras fora do dicionário bilíngue). */
  let mt = $state<TranslateTextResponse | null>(null);
  let mtBusy = $state(false);
  let mtError = $state<string | null>(null);
  /** Cresce a cada pedido de tradução; respostas antigas são ignoradas. */
  let mtRequest = 0;

  function runTranslation(text: string, source: Language | null = null) {
    const request = ++mtRequest;
    mtBusy = true;
    mtError = null;
    translateText(text, source)
      .then((r) => {
        if (request === mtRequest) mt = r;
      })
      .catch((e) => {
        if (request === mtRequest) mtError = String(e);
      })
      .finally(() => {
        if (request === mtRequest) mtBusy = false;
      });
  }

  function resetTranslation() {
    mtRequest++;
    mt = null;
    mtBusy = false;
    mtError = null;
  }

  function accept(next: CaptureResult) {
    if (capture && next.id < capture.id) return;
    capture = next;
    result = null;
    bilingual = null;
    lookupError = null;
    shown = null;
    resetTranslation();
    if (next.text && next.kind === "lookup") search(next.text);
    else if (next.text && next.kind === "sentence" && next.action === "translate") {
      runTranslation(next.text);
    }
  }

  function search(text: string) {
    shown = text;
    searching = true;
    resetTranslation();
    const translate = capture?.action === "translate";
    const empty: TranslateWordResponse | null = null;
    Promise.all([lookup(text), translate ? translateWord(text) : Promise.resolve(empty)])
      .then(([r, b]) => {
        if (shown !== text) return;
        result = r;
        bilingual = b;
        tab = b && b.results.length > 0 ? "bilingual" : "dictionary";
        // Fora do dicionário bilíngue (ex.: palavra em português): tradução automática.
        if (translate && !(b && b.results.length > 0)) runTranslation(text);
        lookupError = null;
        main?.scrollTo(0, 0);
      })
      .catch((e) => (lookupError = String(e)))
      .finally(() => (searching = false));
  }

  const sentenceMode = $derived(
    capture?.text != null && capture.kind === "sentence" && capture.action === "translate",
  );

  const noPacks = $derived(
    result !== null && result.status.packs.length === 0 && result.status.bilingual.length === 0,
  );
  const hasBilingual = $derived(bilingual !== null && bilingual.results.length > 0);
  const elapsedUs = $derived(
    (result?.elapsed_us ?? 0) + (tab === "bilingual" ? (bilingual?.elapsed_us ?? 0) : 0),
  );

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

  <main bind:this={main}>
    {#if capture?.text && capture.kind === "lookup"}
      {#if noPacks && result}
        <p class="empty">Nenhum dicionário encontrado.</p>
        <p class="note">
          Gere os pacotes com <code>cargo run -p builder --release -- build all</code> ou copie
          <code>en.sqlite</code>, <code>pt.sqlite</code> e <code>en-pt.sqlite</code> para uma destas
          pastas:
        </p>
        <ul class="note">
          {#each result.status.searched as dir (dir)}<li><code>{dir}</code></li>{/each}
        </ul>
      {:else if result}
        {#if hasBilingual}
          <div class="tabs" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={tab === "bilingual"}
              class:active={tab === "bilingual"}
              onclick={() => (tab = "bilingual")}>Inglês → Português</button
            >
            <button
              type="button"
              role="tab"
              aria-selected={tab === "dictionary"}
              class:active={tab === "dictionary"}
              onclick={() => (tab = "dictionary")}>Definição</button
            >
          </div>
        {/if}
        {#if !hasBilingual && mt?.translation}
          <p class="mt">
            <span class="mt-label">{mt.source === "pt" ? "Em inglês" : "Em português"}</span>
            {mt.translation}
          </p>
        {/if}
        {#if hasBilingual && tab === "bilingual" && bilingual}
          <BilingualView results={bilingual.results} compact onword={search} />
        {:else}
          <LookupView results={result.results} compact onword={search} />
        {/if}
      {:else if lookupError}
        <p class="error">{lookupError}</p>
      {:else}
        <p class="note">Buscando “{shown}”…</p>
      {/if}
    {:else if sentenceMode && capture?.text}
      <TranslationView
        response={mt}
        original={capture.text}
        busy={mtBusy}
        error={mtError}
        onswap={mt ? () => capture?.text && mt && runTranslation(capture.text, mt.target) : undefined}
      />
      {#if capture.truncated}
        <p class="note">Seleção muito longa: só o começo foi lido e traduzido.</p>
      {/if}
    {:else if capture?.text}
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
      <span class="meta">
        {methodLabel(capture.method)} · {capture.elapsed_ms} ms
        {#if result && !searching}· busca {formatMicros(elapsedUs)}{/if}
        {#if mt?.translation != null && !mtBusy}· tradução {formatMillis(mt.elapsed_ms)}{/if}
      </span>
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
  .tabs {
    display: flex;
    gap: 0.25rem;
    margin: -0.2rem 0 0.6rem;
  }
  .tabs button {
    font: inherit;
    font-size: 0.8rem;
    color: inherit;
    background: none;
    border: 1px solid color-mix(in srgb, currentColor 15%, transparent);
    border-radius: 999px;
    padding: 0.1rem 0.6rem;
    cursor: pointer;
    opacity: 0.7;
  }
  .tabs button.active {
    opacity: 1;
    border-color: #2f6fde;
    background: color-mix(in srgb, #2f6fde 12%, transparent);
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
  .mt {
    margin: 0 0 0.7rem;
    font-size: 1.05rem;
    user-select: text;
  }
  .mt-label {
    display: block;
    font-size: 0.75rem;
    opacity: 0.6;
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
  code {
    font-size: 0.85em;
    overflow-wrap: anywhere;
  }
  ul.note {
    padding-left: 1.1rem;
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
    white-space: nowrap;
    padding: 0.1rem 0.5rem;
    border-radius: 999px;
    background: color-mix(in srgb, #2f6fde 18%, transparent);
  }
  .meta {
    text-align: right;
    opacity: 0.6;
  }
</style>
