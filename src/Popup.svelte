<script lang="ts">
  // Popup que abre perto do cursor quando um atalho dispara (fase 6).
  // Mostra o texto selecionado nas abas Tradução e Dicionário: o atalho de
  // tradução abre na primeira e o do dicionário na segunda. A caixa no topo
  // permite digitar outra consulta (útil quando o programa não deixa ler a
  // seleção), e o ← volta à consulta anterior depois de clicar numa palavra.
  // O atalho do corretor mostra o texto com os erros marcados no lugar das abas.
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
  import { CheckSession, grammarInfo } from "./lib/checker.svelte";
  import GrammarView from "./lib/components/GrammarView.svelte";
  import QueryView, { type Tab, type Timing } from "./lib/components/QueryView.svelte";
  import { openCheck } from "./lib/grammar";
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
  grammarInfo.start();

  const session = new CheckSession("popup");
  /** Mostrando a correção (atalho do corretor). */
  let checking = $state(false);
  /** Saiu da correção para ver uma palavra: o ← volta para ela. */
  let fromCheck = $state(false);
  let copied = $state(false);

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
    fromCheck = false;
    checking = next.action === "check";
    if (checking) {
      shown = null;
      input = next.text ?? "";
      if (next.text && next.kind !== "empty") startCheck(next.text);
      else {
        session.reset();
        queueMicrotask(() => inputEl?.focus());
      }
    } else if (next.text && next.kind !== "empty") {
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

  function startCheck(text: string) {
    copied = false;
    session.reset(text);
    void session.check(null, true);
  }

  /** Palavra clicada na correção: abre no dicionário, aqui mesmo. */
  function onCheckWord(word: string) {
    checking = false;
    fromCheck = true;
    back = [];
    show({ text: word, kind: "lookup", tab: "dictionary" }, false);
  }

  async function copyChecked() {
    await navigator.clipboard.writeText(session.text);
    copied = true;
  }

  async function onsubmit(e: SubmitEvent) {
    e.preventDefault();
    const text = input.trim();
    if (checking) {
      if (text && text !== session.text) startCheck(text);
      inputEl?.blur();
      return;
    }
    if (!text || text === shown?.text) return;
    const kind = await classifyQuery(text);
    if (kind === "empty") return;
    show({ text, kind, tab: shown?.tab ?? tabFor(capture?.action ?? "translate") }, true);
    inputEl?.blur();
  }

  function goBack() {
    const prev = back[back.length - 1];
    if (!prev && fromCheck) {
      checking = true;
      fromCheck = false;
      shown = null;
      input = session.text;
      return;
    }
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
      if (typing && checking && input !== session.text) {
        input = session.text;
        inputEl?.blur();
      } else if (typing && shown && input !== shown.text) {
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
    } else if (checking) {
      if (key === "o" && session.text) {
        e.preventDefault();
        void openCheck(session.text);
      }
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
      disabled={back.length === 0 && !fromCheck}
      onclick={goBack}>←</button
    >
    <form class="search" {onsubmit}>
      <input
        bind:this={inputEl}
        bind:value={input}
        placeholder={checking ? "Digite um texto para corrigir" : "Digite uma palavra ou frase"}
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
        onclick={() =>
          checking
            ? session.text
              ? openCheck(session.text)
              : openMain("check")
            : shown
              ? openSearch(shown.text)
              : openMain("home")}>⤢</button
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
    {#if checking && session.text}
      {@const st = grammarInfo.status}
      {#if st && !st.install && st.state !== "installing"}
        <p class="empty">O corretor ainda não está instalado.</p>
        <p class="note">É um pacote opcional que roda offline no seu computador.</p>
        <button type="button" class="action" onclick={() => openMain("check")}>Baixar na aba Corrigir</button>
      {:else if session.loading}
        <p class="note">
          {st?.state === "starting" || st?.state === "stopped"
            ? "Abrindo o corretor (só na primeira vez)…"
            : "Verificando…"}
        </p>
      {:else if session.error}
        <p class="error">{session.error}</p>
      {:else if session.checkedText !== null}
        {#if session.issues.length === 0}
          <p class="ok">Nenhum erro encontrado.</p>
        {/if}
        <GrammarView {session} compact onword={onCheckWord} />
      {/if}
      {#if capture?.truncated && session.checkedText === capture.text}
        <p class="note">Seleção muito longa: só o começo foi lido.</p>
      {/if}
    {:else if checking}
      <p class="empty">Nenhum texto selecionado.</p>
      <p class="note">Digite ou cole o texto acima para corrigir.</p>
      {#if capture?.error}
        <p class="error">{capture.error}</p>
      {/if}
    {:else if shown}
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

  {#if checking && session.checkedText !== null}
    <footer>
      <span class="meta">
        {session.result
          ? `${session.issues.length} ${session.issues.length === 1 ? "erro" : "erros"} · ${session.result.language} · ${formatMillis(session.result.elapsed_ms)}`
          : ""}
      </span>
      <span class="footer-actions">
        <button type="button" class="link" onclick={copyChecked}>{copied ? "Copiado" : "Copiar texto"}</button>
        <button type="button" class="link" onclick={() => openCheck(session.text)}>Abrir em Corrigir</button>
      </span>
    </footer>
  {:else if shown}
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
  .ok {
    color: #2e7d32;
    font-weight: 600;
    margin: 0 0 0.5rem;
  }
  .action {
    font: inherit;
    color: #fff;
    background: #2f6fde;
    border: none;
    border-radius: 6px;
    padding: 0.3rem 0.8rem;
    margin-top: 0.6rem;
    cursor: pointer;
  }
  .footer-actions {
    display: flex;
    gap: 0.8rem;
    white-space: nowrap;
  }
  .link {
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    padding: 0;
    cursor: pointer;
    text-decoration: underline;
  }
</style>
