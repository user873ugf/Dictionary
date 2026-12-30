<script lang="ts">
  // Janela principal (fase 6): busca, histórico, favoritos, configurações e
  // sobre, numa barra lateral. A busca continua montada ao trocar de página,
  // para não perder o resultado.
  import { listen } from "@tauri-apps/api/event";
  import { getAppInfo, getSettings, recordTranslation, isTauri, type AppInfo, type Page } from "./lib/api";
  import Settings from "./lib/components/Settings.svelte";
  import { formatShortcut } from "./lib/format";
  import { library } from "./lib/library.svelte";
  import { onTranslation } from "./lib/activity";
  import AboutPage from "./lib/pages/AboutPage.svelte";
  import CheckPage from "./lib/pages/CheckPage.svelte";
  import FavoritesPage from "./lib/pages/FavoritesPage.svelte";
  import HistoryPage from "./lib/pages/HistoryPage.svelte";
  import SearchPage from "./lib/pages/SearchPage.svelte";
  import TranslatePage from "./lib/pages/TranslatePage.svelte";
  import XrayPage from "./lib/pages/XrayPage.svelte";

  let info = $state<AppInfo | null>(null);
  let error = $state<string | null>(null);
  let page = $state<Page>("home");
  let searchPage = $state<SearchPage | null>(null);
  let translatePage = $state<TranslatePage | null>(null);
  let checkPage = $state<CheckPage | null>(null);
  let xrayPage = $state<XrayPage | null>(null);

  const PAGES: { page: Page; label: string; icon: string }[] = [
    { page: "home", label: "Buscar", icon: "⌕" },
    { page: "translate", label: "Traduzir", icon: "⇄" },
    { page: "check", label: "Corrigir", icon: "✓" },
    { page: "xray", label: "Raio-X", icon: "◎" },
    { page: "history", label: "Histórico", icon: "↺" },
    { page: "favorites", label: "Favoritos", icon: "☆" },
    { page: "settings", label: "Configurações", icon: "⚙" },
    { page: "about", label: "Sobre", icon: "ⓘ" },
  ];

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
    library.start();
    // Traduções da aba Traduzir vão para o histórico unificado.
    const unTranslation = onTranslation((a) => void recordTranslation(a));
    loadInfo();
    // Se um atalho não pôde ser registrado ao abrir, vai direto às configurações.
    getSettings().then((v) => {
      if (v.status.errors.length > 0) page = "settings";
    });
    const unNavigate = listen<Page>("navigate", (e) => (page = e.payload));
    const unSearch = listen<string>("search", (e) => open(e.payload));
    const unCheck = listen<string>("check-text", (e) => {
      page = "check";
      void checkPage?.checkNow(e.payload);
    });
    return () => {
      void unNavigate.then((f) => f());
      void unSearch.then((f) => f());
      unTranslation();
      void unCheck.then((f) => f());
    };
  });

  // Recarrega atalhos e opções ao voltar de Configurações.
  $effect(() => {
    if (page !== "settings" && isTauri()) loadInfo();
  });

  function open(text: string) {
    page = "home";
    void searchPage?.search(text);
  }

  function go(next: Page) {
    page = next;
    if (next === "home") queueMicrotask(() => searchPage?.focus());
    if (next === "translate") queueMicrotask(() => translatePage?.focus());
    if (next === "xray") queueMicrotask(() => xrayPage?.focus());
  }

  // Arquivo solto na aba Raio-X: abre nela. Em qualquer outra, abre a aba
  // Traduzir com ele (e impede o navegador de abrir o arquivo no lugar do app).
  function ondragover(e: DragEvent) {
    if ([...(e.dataTransfer?.types ?? [])].includes("Files")) e.preventDefault();
  }

  function ondrop(e: DragEvent) {
    const file = e.dataTransfer?.files[0];
    if (!file) return;
    e.preventDefault();
    if (page === "xray") {
      void xrayPage?.openFile(file);
      return;
    }
    page = "translate";
    translatePage?.openFile(file);
  }

  function onkeydown(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && !e.altKey && (e.key === "l" || e.key === "f" || e.key === "k")) {
      e.preventDefault();
      go("home");
    } else if (e.altKey && e.key === "ArrowLeft" && page === "home") {
      e.preventDefault();
      searchPage?.goBack();
    }
  }

  const hint = $derived(
    info
      ? `Dica: selecione um texto em qualquer programa e aperte ${formatShortcut(
          info.settings.shortcuts.translate,
        )} para traduzir ou ${formatShortcut(
          info.settings.shortcuts.dictionary,
        )} para abrir no dicionário ou ${formatShortcut(
          info.settings.shortcuts.check,
        )} para corrigir.`
      : undefined,
  );
</script>

<svelte:window {onkeydown} {ondragover} {ondrop} />

<div class="layout">
  <nav aria-label="Páginas">
    <div class="brand"><span class="logo" aria-hidden="true"></span>Dicionário</div>
    {#each PAGES as p (p.page)}
      <button
        type="button"
        class:active={page === p.page}
        aria-current={page === p.page ? "page" : undefined}
        onclick={() => go(p.page)}
      >
        <span class="icon" aria-hidden="true">{p.icon}</span>
        {p.label}
        {#if p.page === "favorites" && library.favorites.length > 0}
          <span class="count">{library.favorites.length}</span>
        {/if}
      </button>
    {/each}
  </nav>

  <main class:wide={page === "translate"}>
    {#if error}
      <p class="error">{error}</p>
    {/if}

    {#if isTauri()}
      <div class="page" hidden={page !== "home"}>
        <SearchPage bind:this={searchPage} {hint} />
      </div>
      <div class="page" hidden={page !== "translate"}>
        <TranslatePage bind:this={translatePage} />
      </div>
      <!-- Também fica montada, para não perder o texto ao trocar de página. -->
      <div class="page" hidden={page !== "check"}>
        <CheckPage
          bind:this={checkPage}
          onword={open}
          shortcut={info ? formatShortcut(info.settings.shortcuts.check) : undefined}
        />
      </div>
      <div class="page" hidden={page !== "xray"}>
        <XrayPage bind:this={xrayPage} onword={open} />
      </div>
      {#if page === "history"}
        <HistoryPage
          onopen={open}
          disabled={info ? !info.settings.save_history : false}
          onsettings={() => go("settings")}
        />
      {:else if page === "favorites"}
        <FavoritesPage onopen={open} />
      {:else if page === "settings"}
        <h2 class="title">Configurações</h2>
        <Settings />
      {:else if page === "about" && info}
        <AboutPage {info} />
      {/if}
    {/if}
  </main>
</div>

<style>
  .layout {
    display: flex;
    min-height: 100vh;
  }
  nav {
    flex: none;
    width: 12rem;
    padding: 1rem 0.6rem;
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    border-right: 1px solid color-mix(in srgb, currentColor 10%, transparent);
    background: color-mix(in srgb, currentColor 3%, transparent);
    position: sticky;
    top: 0;
    height: 100vh;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-weight: 700;
    font-size: 1.15rem;
    padding: 0 0.6rem 0.9rem;
  }
  /* O desenho serve de máscara: sai na cor do texto, no tema claro e no escuro. */
  .logo {
    flex: none;
    width: 1.6rem;
    height: 1.6rem;
    background: currentColor;
    mask: url("/logo.png") center / contain no-repeat;
  }
  nav button {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    font: inherit;
    color: inherit;
    text-align: left;
    background: none;
    border: none;
    border-radius: 8px;
    padding: 0.45rem 0.6rem;
    cursor: pointer;
    opacity: 0.8;
  }
  nav button:hover {
    opacity: 1;
    background: color-mix(in srgb, currentColor 7%, transparent);
  }
  nav button.active {
    opacity: 1;
    font-weight: 600;
    background: color-mix(in srgb, #2f6fde 14%, transparent);
  }
  .icon {
    width: 1.2rem;
    text-align: center;
    opacity: 0.8;
  }
  .count {
    margin-left: auto;
    font-size: 0.75rem;
    opacity: 0.6;
  }
  main {
    flex: 1;
    min-width: 0;
    max-width: 820px;
    margin: 0 auto;
    padding: 1.5rem 1.5rem 3rem;
  }
  main.wide {
    max-width: 1280px;
  }
  .title {
    margin: 0 0 1rem;
    font-size: 1.2rem;
  }
  .error {
    color: #c62828;
  }
  @media (max-width: 640px) {
    nav {
      width: auto;
    }
    nav button {
      font-size: 0;
      gap: 0;
    }
    nav .icon {
      font-size: 1.1rem;
    }
    .brand,
    .count {
      display: none;
    }
  }
</style>
