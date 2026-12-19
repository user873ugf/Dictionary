<script lang="ts">
  // Busca da janela principal: caixa com autocompletar, resultado nas abas
  // Tradução e Dicionário e, sem consulta, as buscas recentes.
  import {
    classifyQuery,
    completeWord,
    dictionaryStatus,
    searchDefinitions,
    type Completion,
    type DictionaryStatus,
    type Language,
    type TextHit,
  } from "../api";
  import QueryView, { type Tab, type Timing } from "../components/QueryView.svelte";
  import { formatMicros, formatMillis, languageName, posLabel, recentSearches } from "../format";
  import { library } from "../library.svelte";
  import { ShownRecorder } from "../history";

  interface Props {
    /** Atalho de exemplo mostrado na tela vazia. */
    hint?: string;
  }

  let { hint }: Props = $props();

  interface Shown {
    text: string;
    kind: "lookup" | "sentence";
    tab: Tab;
  }

  let query = $state("");
  let completions = $state<Completion[]>([]);
  let active = $state(-1);
  let shown = $state<Shown | null>(null);
  let back = $state<Shown[]>([]);
  let timing = $state<Timing>({ searchUs: null, translateMs: null });
  let definitions = $state<{ text: string; groups: { language: Language; hits: TextHit[] }[] } | null>(
    null,
  );
  let status = $state<DictionaryStatus | null>(null);
  let error = $state<string | null>(null);
  let inputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    dictionaryStatus()
      .then((s) => (status = s))
      .catch((e) => (error = String(e)));
  });

  // Autocompletar enquanto digita (só para palavras, não para frases).
  let completeSeq = 0;
  function oninput() {
    const text = query.trim();
    const seq = ++completeSeq;
    active = -1;
    if (text.length === 0 || text.split(/\s+/).length > 3 || text === shown?.text) {
      completions = [];
      return;
    }
    completeWord(text).then((list) => {
      if (seq === completeSeq) completions = list.slice(0, 10);
    });
  }

  // Histórico: grava o que está na tela, uma vez por aba (Tradução/Dicionário).
  const recorder = new ShownRecorder("main");
  $effect(() => {
    if (shown) recorder.record(shown.text, shown.kind, shown.tab);
  });

  function show(next: Shown, remember = true) {
    if (remember && shown && shown.text !== next.text) back = [...back, { ...shown }];
    shown = next;
    definitions = null;
    query = next.text;
    completions = [];
    completeSeq++;
    error = null;
    recorder.reset();
  }

  /** Consulta o texto (chamado também pelo histórico, favoritos e popup). */
  export async function search(text: string, tab?: Tab) {
    const t = text.trim();
    if (!t) return;
    const kind = await classifyQuery(t);
    if (kind === "empty") return;
    show({ text: t, kind, tab: tab ?? shown?.tab ?? "translation" });
  }

  export function focus() {
    inputEl?.focus();
    inputEl?.select();
  }

  function onsubmit(e: SubmitEvent) {
    e.preventDefault();
    const picked = completions[active];
    void search(picked ? picked.word : query);
  }

  function onkeydown(e: KeyboardEvent) {
    if (completions.length === 0) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      active = (active + 1) % completions.length;
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      active = active <= 0 ? completions.length - 1 : active - 1;
    } else if (e.key === "Escape") {
      completions = [];
      active = -1;
    }
  }

  function searchInDefinitions() {
    const t = query.trim();
    if (!t) return;
    completions = [];
    searchDefinitions(t)
      .then((groups) => {
        definitions = { text: t, groups };
        error = null;
      })
      .catch((e) => (error = String(e)));
  }

  export function goBack() {
    const prev = back[back.length - 1];
    if (!prev) return;
    back = back.slice(0, -1);
    recorder.mark(prev.text, prev.kind, prev.tab);
    shown = prev;
    query = prev.text;
    definitions = null;
  }

  function clear() {
    shown = null;
    definitions = null;
    query = "";
    completions = [];
    back = [];
    inputEl?.focus();
  }

  const recent = $derived(recentSearches(library.history, 12));
</script>

<form class="search" {onsubmit}>
  <button
    type="button"
    class="icon"
    title="Voltar (Alt+←)"
    aria-label="Voltar"
    disabled={back.length === 0}
    onclick={goBack}>←</button
  >
  <div class="field">
    <input
      bind:this={inputEl}
      bind:value={query}
      {oninput}
      {onkeydown}
      placeholder="went, fizeram, by and large, ou uma frase inteira…"
      aria-label="Consulta"
      autocomplete="off"
      spellcheck="false"
      role="combobox"
      aria-expanded={completions.length > 0}
      aria-controls="completions"
    />
    {#if query}
      <button type="button" class="clear" title="Limpar" aria-label="Limpar" onclick={clear}>✕</button>
    {/if}
    {#if completions.length > 0}
      <ul class="completions" id="completions" role="listbox">
        {#each completions as c, i (c.word + c.language)}
          <li role="option" aria-selected={i === active}>
            <button
              type="button"
              class:active={i === active}
              onmousedown={(e) => e.preventDefault()}
              onclick={() => search(c.word)}
            >
              {c.word} <span class="lang">{languageName(c.language)}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
  <button type="submit" class="primary">Buscar</button>
  <button type="button" class="secondary" title="Buscar o texto dentro das definições" onclick={searchInDefinitions}>
    Nas definições
  </button>
</form>

{#if error}
  <p class="error">{error}</p>
{/if}

{#if status && status.packs.length === 0 && status.bilingual.length === 0}
  <p class="note">
    Nenhum dicionário encontrado. Gere com
    <code>cargo run -p builder --release -- build all</code> ou copie os pacotes para uma destas pastas:
    {status.searched.join(" · ")}
  </p>
{/if}

{#if definitions}
  <section class="card">
    <h2>“{definitions.text}” nas definições</h2>
    {#each definitions.groups as d (d.language)}
      <h3 class="sub">{languageName(d.language)}: {d.hits.length} acepções</h3>
      <ul class="hits">
        {#each d.hits as h, i (i)}
          <li>
            <button type="button" class="word" onclick={() => search(h.word, "dictionary")}>{h.word}</button>
            <span class="pos">{posLabel(h.pos)}</span>: {h.gloss}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="note">Nada encontrado.</p>
    {/each}
  </section>
{:else if shown}
  <section class="card result">
    <QueryView
      bind:tab={shown.tab}
      bind:timing
      text={shown.text}
      kind={shown.kind}
      onword={(w, tab) => search(w, tab)}
    />
    {#if timing.searchUs != null || timing.translateMs != null}
      <p class="timing">
        {#if timing.searchUs != null}busca {formatMicros(timing.searchUs)}{/if}
        {#if timing.searchUs != null && timing.translateMs != null}·{/if}
        {#if timing.translateMs != null}tradução {formatMillis(timing.translateMs)}{/if}
      </p>
    {/if}
  </section>
{:else}
  {#if recent.length > 0}
    <section class="card">
      <h2>Buscas recentes</h2>
      <ul class="chips">
        {#each recent as h (h.text)}
          <li>
            <button type="button" class:sentence={!h.is_word} onclick={() => search(h.text)}>
              {h.text}
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
  {#if library.favorites.length > 0}
    <section class="card">
      <h2>Favoritos</h2>
      <ul class="chips">
        {#each library.favorites.slice(0, 12) as f (f.text)}
          <li>
            <button type="button" class:sentence={f.kind === "sentence"} onclick={() => search(f.text)}>
              ★ {f.text}
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
  {#if hint}
    <p class="note howto">{hint}</p>
  {/if}
{/if}

<style>
  .search {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    margin-bottom: 1rem;
  }
  .field {
    position: relative;
    flex: 1;
    min-width: 0;
  }
  .field input {
    width: 100%;
    font: inherit;
    font-size: 1.05rem;
    padding: 0.55rem 2.2rem 0.55rem 0.8rem;
    border-radius: 10px;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    background: transparent;
    color: inherit;
  }
  .field input:focus {
    outline: none;
    border-color: #2f6fde;
  }
  .clear {
    position: absolute;
    right: 0.4rem;
    top: 50%;
    transform: translateY(-50%);
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    opacity: 0.5;
    cursor: pointer;
  }
  .completions {
    position: absolute;
    z-index: 10;
    top: calc(100% + 4px);
    left: 0;
    right: 0;
    list-style: none;
    margin: 0;
    padding: 0.25rem;
    border-radius: 10px;
    border: 1px solid color-mix(in srgb, currentColor 18%, transparent);
    background: var(--surface);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.15);
  }
  .completions button {
    display: block;
    width: 100%;
    text-align: left;
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    border-radius: 6px;
    padding: 0.3rem 0.6rem;
    cursor: pointer;
  }
  .completions button:hover,
  .completions button.active {
    background: color-mix(in srgb, #2f6fde 14%, transparent);
  }
  .lang,
  .pos {
    opacity: 0.55;
    font-size: 0.8em;
  }
  .icon {
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    width: 2.2rem;
    height: 2.2rem;
    flex: none;
    border-radius: 8px;
    cursor: pointer;
    opacity: 0.7;
  }
  .icon:disabled {
    opacity: 0.25;
    cursor: default;
  }
  .primary,
  .secondary {
    font: inherit;
    padding: 0.5rem 0.9rem;
    border-radius: 8px;
    border: none;
    cursor: pointer;
    white-space: nowrap;
  }
  .primary {
    background: #2f6fde;
    color: white;
  }
  .secondary {
    background: color-mix(in srgb, currentColor 12%, transparent);
    color: inherit;
  }
  .card {
    background: color-mix(in srgb, currentColor 4%, transparent);
    border-radius: 12px;
    padding: 1rem 1.25rem;
    margin-bottom: 1rem;
  }
  .result {
    user-select: text;
  }
  h2 {
    margin: 0 0 0.6rem;
    font-size: 1rem;
  }
  .chips {
    list-style: none;
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    padding: 0;
    margin: 0;
  }
  .chips button {
    font: inherit;
    font-size: 0.92rem;
    color: inherit;
    padding: 0.2rem 0.7rem;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    background: none;
    cursor: pointer;
    max-width: 22rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chips button.sentence {
    font-style: italic;
  }
  .chips button:hover {
    border-color: #2f6fde;
  }
  .hits {
    padding-left: 1.1rem;
    margin: 0.3rem 0 0.8rem;
  }
  .hits .word {
    font: inherit;
    font-weight: 600;
    color: #2f6fde;
    background: none;
    border: none;
    padding: 0;
    cursor: pointer;
  }
  .sub {
    font-size: 0.9rem;
    margin: 0.8rem 0 0;
  }
  .timing {
    margin: 1rem 0 0;
    font-size: 0.8rem;
    opacity: 0.55;
    text-align: right;
  }
  .note {
    opacity: 0.7;
    font-size: 0.9rem;
  }
  .howto {
    line-height: 1.7;
  }
  code {
    font-size: 0.85em;
    overflow-wrap: anywhere;
  }
  .error {
    color: #c62828;
  }
</style>
