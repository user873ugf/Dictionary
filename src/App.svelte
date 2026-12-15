<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import {
    classifyQuery,
    getAppInfo,
    getSettings,
    isTauri,
    type AppInfo,
    type Page,
    type QueryKind,
  } from "./lib/api";
  import Settings from "./lib/components/Settings.svelte";
  import { formatShortcut, packFileName, queryKindLabel } from "./lib/format";

  let info = $state<AppInfo | null>(null);
  let error = $state<string | null>(null);
  let query = $state("");
  let kind = $state<QueryKind>("empty");
  let page = $state<Page>("home");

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
    const text = query;
    if (!isTauri()) return;
    classifyQuery(text).then((value) => {
      if (text === query) kind = value;
    });
  });
</script>

<main>
  <header>
    <h1>Dicionário</h1>
    <p class="subtitle">Dicionário e tradutor offline · fase 1</p>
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

    <section class="card">
      <h2>Teste rápido</h2>
      <label>
        Texto
        <input bind:value={query} placeholder="went, by and large, I went home." />
      </label>
      <p class="kind">{queryKindLabel(kind)}</p>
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
  label {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  input {
    font: inherit;
    padding: 0.5rem 0.75rem;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    background: transparent;
    color: inherit;
  }
  .kind {
    margin: 0.5rem 0 0;
    font-weight: 600;
  }
  .error {
    color: #c62828;
  }
</style>
