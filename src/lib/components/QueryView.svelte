<script lang="ts" module>
  export type Tab = "translation" | "dictionary";

  export interface Timing {
    /** Busca nos dicionários, em microssegundos. */
    searchUs: number | null;
    /** Tradução automática, em milissegundos. */
    translateMs: number | null;
  }
</script>

<script lang="ts">
  // Resultado de uma consulta, com as abas Tradução e Dicionário (fase 6).
  // Usado pelo popup (compacto) e pela busca da janela principal.
  //
  // Palavra: Tradução mostra o verbete bilíngue EN→PT; sem ele (uma palavra
  // em português, por exemplo), a tradução automática. Dicionário mostra o
  // verbete monolíngue. Frase: Tradução mostra o tradutor offline;
  // Dicionário lista as palavras da frase para consultar uma a uma.
  import { untrack } from "svelte";
  import {
    lookup,
    translateText,
    translateWord,
    type Language,
    type LookupResponse,
    type TranslateTextResponse,
    type TranslateWordResponse,
  } from "../api";
  import { sentenceWords } from "../format";
  import { pickPronunciation, type Spoken } from "../speech";
  import BilingualView from "./BilingualView.svelte";
  import FavoriteButton from "./FavoriteButton.svelte";
  import LookupView from "./LookupView.svelte";
  import SpeakButton from "./SpeakButton.svelte";
  import TranslationView from "./TranslationView.svelte";

  interface Props {
    text: string;
    kind: "lookup" | "sentence";
    tab?: Tab;
    compact?: boolean;
    /** Consultar outra palavra (sinônimo, lema, palavra da frase). */
    onword?: (word: string, tab: Tab) => void;
    timing?: Timing;
    /** Mostra a frase original embaixo da tradução. */
    showOriginal?: boolean;
  }

  let {
    text,
    kind,
    tab = $bindable("translation"),
    compact = false,
    onword,
    timing = $bindable({ searchUs: null, translateMs: null }),
    showOriginal = true,
  }: Props = $props();

  let result = $state<LookupResponse | null>(null);
  let bilingual = $state<TranslateWordResponse | null>(null);
  let loadError = $state<string | null>(null);
  let mt = $state<TranslateTextResponse | null>(null);
  let mtBusy = $state(false);
  let mtError = $state<string | null>(null);
  let mtStarted = $state(false);
  /** Cresce a cada consulta; respostas antigas são ignoradas. */
  let request = 0;

  let speakButton = $state<SpeakButton | null>(null);
  let favoriteButton = $state<FavoriteButton | null>(null);

  function runTranslation(t: string, source: Language | null = null) {
    const id = request;
    mtStarted = true;
    mtBusy = true;
    mtError = null;
    translateText(t, source)
      .then((r) => {
        if (id !== request) return;
        mt = r;
        timing = { ...timing, translateMs: r.translation != null ? r.elapsed_ms : null };
      })
      .catch((e) => {
        if (id === request) mtError = String(e);
      })
      .finally(() => {
        if (id === request) mtBusy = false;
      });
  }

  function load(t: string, k: "lookup" | "sentence") {
    const id = ++request;
    result = null;
    bilingual = null;
    loadError = null;
    mt = null;
    mtBusy = false;
    mtError = null;
    mtStarted = false;
    timing = { searchUs: null, translateMs: null };
    if (k !== "lookup") return;
    Promise.all([lookup(t), translateWord(t)])
      .then(([r, b]) => {
        if (id !== request) return;
        result = r;
        bilingual = b;
        timing = { ...timing, searchUs: r.elapsed_us + b.elapsed_us };
      })
      .catch((e) => {
        if (id === request) loadError = String(e);
      });
  }

  $effect(() => {
    const t = text;
    const k = kind;
    untrack(() => load(t, k));
  });

  const hasBilingual = $derived(bilingual !== null && bilingual.results.length > 0);
  const hasEntries = $derived(result?.results.some((r) => r.entries.length > 0) ?? false);
  const noPacks = $derived(
    result !== null && result.status.packs.length === 0 && result.status.bilingual.length === 0,
  );
  /** A aba Tradução precisa do tradutor automático. */
  const needsMt = $derived(kind === "sentence" || (bilingual !== null && !hasBilingual));

  // Só traduz quando a aba Tradução é aberta (o tradutor é o passo mais lento).
  $effect(() => {
    if (tab === "translation" && needsMt && !mtStarted) {
      untrack(() => runTranslation(text));
    }
  });

  const spoken = $derived.by((): Spoken | null => {
    if (kind === "lookup") return result ? pickPronunciation(text, result.results) : null;
    // Frase: lê o original com a voz do sistema, no idioma detectado.
    return { text, language: mt?.source ?? "en", ipa: null, audioUrl: null };
  });

  const words = $derived(kind === "sentence" ? sentenceWords(text) : []);

  /** Atalhos do popup. */
  export function speakNow() {
    void speakButton?.play();
  }
  export function toggleFavorite() {
    void favoriteButton?.toggle();
  }
</script>

<div class="query" class:compact>
  <div class="bar">
    <div class="tabs" role="tablist">
      <button
        type="button"
        role="tab"
        aria-selected={tab === "translation"}
        class:active={tab === "translation"}
        title="Tradução (Ctrl+1)"
        onclick={() => (tab = "translation")}>Tradução</button
      >
      <button
        type="button"
        role="tab"
        aria-selected={tab === "dictionary"}
        class:active={tab === "dictionary"}
        title="Dicionário (Ctrl+2)"
        onclick={() => (tab = "dictionary")}>Dicionário</button
      >
    </div>
    <div class="tools">
      {#if spoken?.ipa}<span class="ipa">{spoken.ipa}</span>{/if}
      {#if spoken}<SpeakButton bind:this={speakButton} {spoken} />{/if}
      <FavoriteButton bind:this={favoriteButton} {text} />
    </div>
  </div>

  {#if loadError}
    <p class="error">{loadError}</p>
  {:else if noPacks && result}
    <p class="empty">Nenhum dicionário encontrado.</p>
    <p class="note">
      Gere os pacotes com <code>cargo run -p builder --release -- build all</code> ou copie
      <code>en.sqlite</code>, <code>pt.sqlite</code> e <code>en-pt.sqlite</code> para uma destas pastas:
    </p>
    <ul class="note">
      {#each result.status.searched as dir (dir)}<li><code>{dir}</code></li>{/each}
    </ul>
  {:else if tab === "translation"}
    {#if kind === "sentence"}
      <TranslationView
        response={mt}
        original={text}
        busy={mtBusy}
        error={mtError}
        {showOriginal}
        onswap={mt ? () => mt && runTranslation(text, mt.target) : undefined}
      />
    {:else if !result}
      <p class="note">Buscando “{text}”…</p>
    {:else if hasBilingual && bilingual}
      <BilingualView results={bilingual.results} {compact} onword={(w) => onword?.(w, "translation")} />
    {:else}
      <TranslationView
        response={mt}
        original={text}
        busy={mtBusy}
        error={mtError}
        showOriginal={false}
        onswap={mt ? () => mt && runTranslation(text, mt.target) : undefined}
      />
      <p class="note">
        Sem verbete no dicionário bilíngue: tradução automática.
        {#if hasEntries}
          <button type="button" class="link" onclick={() => (tab = "dictionary")}>Ver a definição</button>
        {/if}
      </p>
    {/if}
  {:else if kind === "sentence"}
    {#if words.length === 0}
      <p class="note">Nenhuma palavra para consultar.</p>
    {:else}
      <p class="note first">Consultar uma palavra da frase:</p>
      <ul class="words">
        {#each words as w (w)}
          <li><button type="button" onclick={() => onword?.(w, "dictionary")}>{w}</button></li>
        {/each}
      </ul>
      {#if showOriginal}<blockquote>{text}</blockquote>{/if}
    {/if}
  {:else if result}
    <LookupView results={result.results} {compact} onword={(w) => onword?.(w, "dictionary")} />
  {:else}
    <p class="note">Buscando “{text}”…</p>
  {/if}
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    margin-bottom: 0.7rem;
  }
  .tabs {
    display: flex;
    gap: 0.25rem;
  }
  .tabs button {
    font: inherit;
    font-size: 0.85rem;
    color: inherit;
    background: none;
    border: 1px solid color-mix(in srgb, currentColor 15%, transparent);
    border-radius: 999px;
    padding: 0.15rem 0.75rem;
    cursor: pointer;
    opacity: 0.75;
  }
  .compact .tabs button {
    font-size: 0.8rem;
    padding: 0.1rem 0.6rem;
  }
  .tabs button.active {
    opacity: 1;
    border-color: #2f6fde;
    background: color-mix(in srgb, #2f6fde 12%, transparent);
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 0.15rem;
    min-width: 0;
  }
  .ipa {
    font-family: "Segoe UI", "Noto Sans", "DejaVu Sans", sans-serif;
    font-size: 0.9rem;
    opacity: 0.75;
    margin-right: 0.2rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .words {
    list-style: none;
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    padding: 0;
    margin: 0.4rem 0 0.8rem;
  }
  .words button {
    font: inherit;
    font-size: 0.9rem;
    color: inherit;
    padding: 0.15rem 0.6rem;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    background: none;
    cursor: pointer;
  }
  .words button:hover {
    border-color: #2f6fde;
  }
  blockquote {
    margin: 0;
    padding-left: 0.7rem;
    border-left: 3px solid color-mix(in srgb, currentColor 15%, transparent);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    opacity: 0.7;
    font-size: 0.9rem;
    user-select: text;
  }
  .empty {
    margin: 0 0 0.4rem;
    font-weight: 600;
  }
  .note {
    margin: 0.5rem 0 0;
    opacity: 0.7;
    font-size: 0.9rem;
  }
  .note.first {
    margin-top: 0;
  }
  ul.note {
    padding-left: 1.1rem;
  }
  code {
    font-size: 0.85em;
    overflow-wrap: anywhere;
  }
  .error {
    color: #c62828;
    font-size: 0.85rem;
  }
  .link {
    font: inherit;
    color: #2f6fde;
    background: none;
    border: none;
    padding: 0;
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
</style>
