<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import {
    completeWord,
    dictionaryStatus,
    getAppInfo,
    getSettings,
    isTauri,
    lookup,
    searchDefinitions,
    translateWord,
    type AppInfo,
    type Completion,
    type DictionaryStatus,
    type LookupResponse,
    type Page,
    type TextHit,
    type Language,
    type TranslateWordResponse,
  } from "./lib/api";
  import BilingualView from "./lib/components/BilingualView.svelte";
  import LookupView from "./lib/components/LookupView.svelte";
  import Settings from "./lib/components/Settings.svelte";
  import { formatMicros, formatShortcut, languageName, packFileName, posLabel } from "./lib/format";

  let info = $state<AppInfo | null>(null);
  let error = $state<string | null>(null);
  let page = $state<Page>("home");

  // Busca no dicionário.
  let query = $state("");
  let completions = $state<Completion[]>([]);
  let result = $state<LookupResponse | null>(null);
  let bilingual = $state<TranslateWordResponse | null>(null);
  let definitions = $state<{ language: Language; hits: TextHit[] }[] | null>(null);
  let status = $state<DictionaryStatus | null>(null);
  let searchError = $state<string | null>(null);

  function loadInfo() {
    getAppInfo()
      .then((value) => (info = value))
      .catch((e) => (error = String(e)));
  }

  $effect(() => {
    if (!isTauri()) {
      error = "Abra pelo app (npm run tauri dev) para falar com o núcleo Rust.";
      return;
    }
    loadInfo();
    // Se um atalho não pôde ser registrado ao abrir, vai direto às configurações.
    getSettings().then((v) => {
      if (v.status.errors.length > 0) page = "settings";
    });
    const unlisten = listen<Page>("navigate", (e) => (page = e.payload));
    return () => void unlisten.then((f) => f());
  });

  $effect(() => {
    if (page === "home" && isTauri()) loadInfo();
  });

  $effect(() => {
    if (!isTauri()) return;
    dictionaryStatus()
      .then((s) => (status = s))
      .catch((e) => (searchError = String(e)));
  });

  // Autocompletar enquanto digita.
  $effect(() => {
    const text = query.trim();
    if (!isTauri() || text.length === 0) {
      completions = [];
      return;
    }
    completeWord(text).then((list) => {
      if (text === query.trim()) completions = list;
    });
  });

  function search(text: string) {
    const t = text.trim();
    if (!t) return;
    query = t;
    completions = [];
    definitions = null;
    Promise.all([lookup(t), translateWord(t)])
      .then(([r, b]) => {
        result = r;
        bilingual = b;
        status = r.status;
        searchError = null;
      })
      .catch((e) => (searchError = String(e)));
  }

  function searchInDefinitions() {
    const t = query.trim();
    if (!t) return;
    completions = [];
    searchDefinitions(t)
      .then((r) => (definitions = r))
      .catch((e) => (searchError = String(e)));
  }

  function onsubmit(e: SubmitEvent) {
    e.preventDefault();
    search(query);
  }
</script>

<main>
  <header>
    <h1>Dicionário</h1>
    <p class="subtitle">Dicionário e tradutor offline · fase 5</p>
    <nav>
      <button type="button" class:active={page === "home"} onclick={() => (page = "home")}>
        Início
      </button>
      <button type="button" class:active={page === "settings"} onclick={() => (page = "settings")}>
        Configurações
      </button>
    </nav>
  </header>

  {#if error}
    <p class="error">{error}</p>
  {/if}

  {#if page === "settings" && isTauri()}
    <Settings />
  {:else if info}
    <section class="card">
      <h2>Buscar no dicionário</h2>
      <form {onsubmit} class="search">
        <input
          bind:value={query}
          placeholder="went, fizeram, by and large…"
          autocomplete="off"
          spellcheck="false"
        />
        <button type="submit">Buscar</button>
        <button type="button" class="secondary" onclick={searchInDefinitions}>
          Nas definições
        </button>
      </form>
      {#if completions.length > 0}
        <ul class="completions">
          {#each completions as c (c.word + c.language)}
            <li>
              <button type="button" onclick={() => search(c.word)}>
                {c.word} <span class="lang">{c.language}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      {#if searchError}
        <p class="error">{searchError}</p>
      {/if}
      {#if status && status.packs.length === 0}
        <p class="note">
          Nenhum dicionário encontrado. Gere com
          <code>cargo run -p builder --release -- build all</code> ou copie os pacotes para uma destas
          pastas: {status.searched.join(" · ")}
        </p>
      {/if}
      {#if definitions}
        {#each definitions as d (d.language)}
          <h3 class="sub">{languageName(d.language)}: {d.hits.length} acepções</h3>
          <ul class="hits">
            {#each d.hits as h, i (i)}
              <li>
                <button type="button" class="word" onclick={() => search(h.word)}>{h.word}</button>
                <span class="pos">{posLabel(h.pos)}</span>: {h.gloss}
              </li>
            {/each}
          </ul>
        {/each}
      {:else if result}
        <p class="note">
          Busca em {formatMicros(result.elapsed_us + (bilingual?.elapsed_us ?? 0))}
        </p>
        {#if bilingual && bilingual.results.length > 0}
          <h3 class="sub">Inglês → Português</h3>
          <BilingualView results={bilingual.results} onword={search} />
          <h3 class="sub">Definições</h3>
        {/if}
        <LookupView results={result.results} onword={search} />
      {/if}
    </section>

    <section class="card">
      <h2>Como usar</h2>
      <p class="howto">
        Selecione um texto em qualquer programa e aperte
        <kbd>{formatShortcut(info.settings.shortcuts.translate, info.os)}</kbd> para traduzir ou
        <kbd>{formatShortcut(info.settings.shortcuts.dictionary, info.os)}</kbd> para abrir no
        dicionário. O app continua na bandeja quando esta janela é fechada; para sair, use o menu do
        ícone da bandeja.
      </p>
    </section>

    <section class="card">
      <h2>Ambiente</h2>
      <dl>
        <dt>Versão</dt>
        <dd>{info.version}</dd>
        <dt>Sistema</dt>
        <dd>{info.os}</dd>
        <dt>Captura de seleção</dt>
        <dd>{info.selection_backend}</dd>
        <dt>Dicionários</dt>
        <dd>
          {#if !status}
            carregando…
          {:else if status.packs.length === 0}
            nenhum encontrado
          {:else}
            {#each status.packs as p (p.path)}
              <div>{languageName(p.language)}: {p.words.toLocaleString("pt-BR")} palavras · <code>{p.path}</code></div>
            {/each}
            {#each status.bilingual as b (b.path)}
              <div>
                {languageName(b.source)} → {languageName(b.target)}: {b.entries.toLocaleString("pt-BR")}
                verbetes · <code>{b.path}</code>
              </div>
            {:else}
              <div class="note">
                Sem o bilíngue <code>en-pt.sqlite</code>: gere com
                <code>cargo run -p builder --release -- build en-pt</code>
              </div>
            {/each}
            <div class="note">aberto em {status.load_ms} ms</div>
          {/if}
          {#each status?.errors ?? [] as e (e)}<div class="error">{e}</div>{/each}
        </dd>
      </dl>
    </section>

    <section class="card">
      <h2>Configuração atual</h2>
      <dl>
        <dt>Traduzir seleção</dt>
        <dd><kbd>{formatShortcut(info.settings.shortcuts.translate, info.os)}</kbd></dd>
        <dt>Abrir no dicionário</dt>
        <dd><kbd>{formatShortcut(info.settings.shortcuts.dictionary, info.os)}</kbd></dd>
        <dt>Pacotes</dt>
        <dd>{info.settings.packs.map(packFileName).join(", ")}</dd>
        <dt>Iniciar com o sistema</dt>
        <dd>{info.settings.autostart ? "Sim" : "Não"}</dd>
        <dt>Fontes de dados</dt>
        <dd>{info.settings.data_sources === "open_only" ? "Só fontes abertas" : "Abertas e licenciadas"}</dd>
      </dl>
    </section>

  {/if}
</main>

<style>
  main {
    max-width: 720px;
    margin: 0 auto;
    padding: 2rem 1.5rem;
  }
  h1 {
    margin: 0;
    font-size: 2rem;
  }
  nav {
    display: flex;
    gap: 0.25rem;
    margin-bottom: 1.25rem;
    border-bottom: 1px solid color-mix(in srgb, currentColor 15%, transparent);
  }
  nav button {
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    border-bottom: 2px solid transparent;
    padding: 0.4rem 0.8rem;
    margin-bottom: -1px;
    cursor: pointer;
    opacity: 0.7;
  }
  nav button.active {
    opacity: 1;
    border-bottom-color: #2f6fde;
    font-weight: 600;
  }
  .howto {
    margin: 0;
    line-height: 1.8;
  }
  .subtitle {
    margin: 0.25rem 0 1rem;
    opacity: 0.7;
  }
  .card {
    background: color-mix(in srgb, currentColor 4%, transparent);
    border-radius: 12px;
    padding: 1rem 1.25rem;
    margin-bottom: 1rem;
  }
  h2 {
    margin: 0 0 0.75rem;
    font-size: 1rem;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.35rem 1.5rem;
    margin: 0;
  }
  dt {
    opacity: 0.7;
  }
  dd {
    margin: 0;
  }
  kbd {
    font-family: ui-monospace, monospace;
    font-size: 0.9em;
    padding: 0.1rem 0.4rem;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    border-radius: 6px;
  }
  input {
    font: inherit;
    padding: 0.5rem 0.75rem;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    background: transparent;
    color: inherit;
  }
  .search {
    display: flex;
    gap: 0.5rem;
  }
  .search input {
    flex: 1;
  }
  .search button {
    font: inherit;
    padding: 0.45rem 0.9rem;
    border-radius: 8px;
    border: none;
    background: #2f6fde;
    color: white;
    cursor: pointer;
  }
  .search button.secondary {
    background: color-mix(in srgb, currentColor 12%, transparent);
    color: inherit;
  }
  .completions {
    list-style: none;
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    padding: 0;
    margin: 0.5rem 0 0;
  }
  .completions button {
    font: inherit;
    font-size: 0.9rem;
    color: inherit;
    padding: 0.15rem 0.6rem;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    background: none;
    cursor: pointer;
  }
  .completions .lang,
  .pos {
    opacity: 0.55;
    font-size: 0.8em;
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
  .note {
    opacity: 0.7;
    font-size: 0.9rem;
  }
  code {
    font-size: 0.85em;
    overflow-wrap: anywhere;
  }
  .error {
    color: #c62828;
  }
</style>
