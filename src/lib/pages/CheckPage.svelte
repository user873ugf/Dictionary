<script lang="ts">
  // Aba Corrigir: escrever ou colar um texto e ver os erros de ortografia,
  // gramática, pontuação, tipografia e estilo (LanguageTool offline), com
  // filtros por tipo, o histórico de erros e o dicionário pessoal.
  import { CheckSession, grammarInfo } from "../checker.svelte";
  import CorrectionHistory from "../components/CorrectionHistory.svelte";
  import GrammarView from "../components/GrammarView.svelte";
  import LanguageSpans from "../components/LanguageSpans.svelte";
  import MonitorPanel from "../components/MonitorPanel.svelte";
  import { formatMillis } from "../format";
  import { monitorSetEnabled } from "../monitor";
  import { getSettings } from "../api";
  import { cssText, defaultStyles, inlineMarkCss, styleFor, type UnderlineStyles } from "../underline";
  import {
    CATEGORIES,
    countByCategory,
    grammarCancelInstall,
    grammarInstall,
    grammarSetRule,
    grammarSetWord,
    grammarStart,
    grammarUninstall,
    languageLabel,
    segments,
    type Category,
  } from "../grammar";

  interface Props {
    /** Abre a palavra na busca do dicionário. */
    onword: (word: string) => void;
    shortcut?: string;
  }

  let { onword, shortcut }: Props = $props();

  grammarInfo.start();
  const session = new CheckSession("checker");

  let language = $state("auto");
  let hidden = $state<Set<Category>>(new Set());
  let textarea = $state<HTMLTextAreaElement | null>(null);
  let copied = $state(false);
  let newWord = $state("");
  let confirmingUninstall = $state(false);

  const status = $derived(grammarInfo.status);
  const installed = $derived(status !== null && status.install !== null);
  const visible = (i: { category: Category }) => !hidden.has(i.category);
  const counts = $derived(countByCategory(session.issues));
  const shownCount = $derived(session.issues.filter(visible).length);

  // Marcas dentro da própria caixa de texto, com a aparência escolhida em
  // Configurações (a mesma do corretor no PC inteiro).
  let markStyles = $state<UnderlineStyles>(defaultStyles());
  void getSettings()
    .then((v) => {
      if (v.settings.monitor.underline) markStyles = v.settings.monitor.underline;
    })
    .catch(() => {});
  /** Baixa o corretor e já deixa ligado o que marca os erros nos outros programas. */
  async function installEverywhere() {
    try {
      await monitorSetEnabled(true);
    } finally {
      await grammarInstall();
    }
  }

  const inlineSegments = $derived(
    session.stale || session.checkedText === null ? [] : segments(session.text, session.issues, visible),
  );
  let backdrop = $state<HTMLDivElement | null>(null);
  function syncScroll() {
    if (backdrop && textarea) {
      backdrop.scrollTop = textarea.scrollTop;
      backdrop.scrollLeft = textarea.scrollLeft;
    }
  }

  /** Português e inglês primeiro; o resto em ordem alfabética. */
  const languages = $derived.by(() => {
    const list = status?.languages ?? [];
    const main = ["pt-BR", "pt-PT", "en-US", "en-GB"];
    const first = main.filter((c) => list.some((l) => l.long_code === c) || list.length === 0);
    const rest = list.filter((l) => l.code !== "pt" && l.code !== "en");
    return { first, rest };
  });

  /** Verifica o texto (pedido pelo usuário: os erros vão para o histórico). */
  export async function checkNow(text?: string) {
    if (text !== undefined) {
      session.reset(text);
      queueMicrotask(() => textarea?.focus());
    }
    await session.check(language, true);
  }

  // Verificação automática ao parar de digitar, sem gravar no histórico.
  let timer: ReturnType<typeof setTimeout> | undefined;
  function oninput() {
    copied = false;
    clearTimeout(timer);
    if (!grammarInfo.ready || session.checkedText === null) return;
    timer = setTimeout(() => void session.check(language, false), 900);
  }

  function onkeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      void checkNow();
    }
  }

  function toggle(cat: Category) {
    const next = new Set(hidden);
    if (next.has(cat)) next.delete(cat);
    else next.add(cat);
    hidden = next;
  }

  async function copy() {
    await navigator.clipboard.writeText(session.text);
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }

  async function addWord(e: SubmitEvent) {
    e.preventDefault();
    const word = newWord.trim();
    if (!word) return;
    await grammarSetWord(word, true);
    newWord = "";
  }

  async function uninstall() {
    if (!confirmingUninstall) {
      confirmingUninstall = true;
      setTimeout(() => (confirmingUninstall = false), 4000);
      return;
    }
    confirmingUninstall = false;
    await grammarUninstall();
  }

  function stepLabel(step: string): string {
    switch (step) {
      case "download_java":
        return "Baixando o Java";
      case "download_language_tool":
        return "Baixando o LanguageTool";
      case "extract":
        return "Extraindo os arquivos";
      default:
        return "Concluindo";
    }
  }

  function mb(bytes: number): string {
    return `${Math.round(bytes / 1048576)} MB`;
  }
</script>

<div class="head">
  <h2>Corrigir</h2>
  {#if installed}
    <select bind:value={language} aria-label="Idioma do texto" onchange={() => session.checkedText && checkNow()}>
      <option value="auto">Detectar idioma</option>
      {#each languages.first as code (code)}
        <option value={code}>{languageLabel(code)}</option>
      {/each}
      {#if languages.rest.length > 0}
        <optgroup label="Outros idiomas">
          {#each languages.rest as l (l.long_code)}
            <option value={l.long_code}>{languageLabel(l.long_code) === l.long_code ? l.name : languageLabel(l.long_code)}</option>
          {/each}
        </optgroup>
      {/if}
    </select>
  {/if}
</div>

{#if status === null}
  <p class="note">Carregando…</p>
{:else if status.state === "installing"}
  <section class="card">
    <h3>Instalando o corretor</h3>
    {#if status.progress}
      <p>
        {stepLabel(status.progress.step)}
        {#if status.progress.step !== "extract" && status.progress.done > 0}
          · {mb(status.progress.done)}{status.progress.total ? ` de ${mb(status.progress.total)}` : ""}
        {/if}
      </p>
      <progress
        max={status.progress.total ?? undefined}
        value={status.progress.step === "extract" ? undefined : status.progress.done}
      ></progress>
    {:else}
      <p>Preparando…</p>
      <progress></progress>
    {/if}
    <button type="button" onclick={() => grammarCancelInstall()}>Cancelar</button>
  </section>
{:else if !installed}
  <section class="card">
    <h3>Corretor de texto offline</h3>
    <p>
      O corretor usa o <strong>LanguageTool</strong>, que roda no seu computador, sem internet,
      e encontra erros de ortografia, gramática (concordância, regência, crase, conjugação),
      pontuação, tipografia e estilo em português, inglês e mais de 20 outros idiomas.
    </p>
    <p class="note">
      É um pacote opcional de cerca de {status.download_mb} MB (o LanguageTool e um Java só para
      ele). Com o corretor aberto, o app usa de 500 MB a 1 GB de memória a mais.
      {#if status.install_dir}Ele fica em <code>{status.install_dir}</code>.{/if}
    </p>
    <p class="note">
      Depois do download, esta aba mostra a caixa para colar um texto, os erros por tipo, o dicionário
      pessoal e o corretor no PC inteiro, que marca os erros em qualquer programa enquanto você
      escreve.
    </p>
    {#if status.install_error}
      <p class="error">A instalação falhou: {status.install_error}</p>
    {/if}
    <div class="choices">
      <button type="button" class="primary" onclick={installEverywhere}>Baixar e ligar no PC inteiro</button>
      <button type="button" onclick={() => grammarInstall()}>Baixar só para esta aba</button>
    </div>
  </section>
{:else}
  <div class="editor">
    <div class="backdrop" bind:this={backdrop} aria-hidden="true">
      {#each inlineSegments as seg (seg.start)}
        {#if seg.issue === null}{seg.text}{:else}<mark
            style={cssText(inlineMarkCss(styleFor(markStyles, session.issues[seg.issue].category)))}
            >{seg.text}</mark
          >{/if}
      {/each}{"\n"}
    </div>
    <textarea
      bind:this={textarea}
      bind:value={session.text}
      {oninput}
      {onkeydown}
      onscroll={syncScroll}
      rows="8"
      placeholder="Escreva ou cole um texto e aperte Verificar (Ctrl+Enter)."
      spellcheck="false"
    ></textarea>
  </div>

  <div class="toolbar">
    <button
      type="button"
      class="primary"
      disabled={!session.text.trim() || session.loading || status.state === "starting"}
      onclick={() => checkNow()}
    >
      {session.loading ? "Verificando…" : "Verificar"}
    </button>
    <button
      type="button"
      disabled={session.stale || shownCount === 0 || !session.issues.some((i) => visible(i) && i.replacements.length > 0)}
      title="Aplica a primeira sugestão de cada erro mostrado"
      onclick={() => session.replaceAll(visible)}>Aplicar todas</button
    >
    <button type="button" disabled={!session.text} onclick={copy}>{copied ? "Copiado" : "Copiar texto"}</button>
    <button type="button" disabled={!session.text} onclick={() => session.reset()}>Limpar</button>
    <span class="meta">
      {#if status.state === "starting"}
        Abrindo o corretor…
      {:else if status.state === "stopped"}
        O corretor abre na primeira verificação.
      {:else if session.result && !session.stale}
        {session.result.detected && session.spans.some((s) => s.language && s.language !== session.result?.language)
          ? "Vários idiomas (detectados)"
          : `${languageLabel(session.result.language)}${session.result.detected ? " (detectado)" : ""}`} ·
        {formatMillis(session.result.elapsed_ms)}
      {:else if session.stale && session.loading}
        Verificando…
      {/if}
    </span>
  </div>

  {#if status.state === "failed"}
    <div class="error-box">
      <p>{status.error}</p>
      <button type="button" onclick={() => grammarStart()}>Tentar de novo</button>
    </div>
  {/if}
  {#if session.error}
    <p class="error">{session.error}</p>
  {/if}

  {#if session.checkedText !== null}
    <div class="filters" role="group" aria-label="Tipos de erro">
      {#each CATEGORIES as cat (cat.id)}
        {@const n = counts.get(cat.id) ?? 0}
        {#if n > 0 || cat.id !== "other"}
          <button
            type="button"
            class="chip"
            class:off={hidden.has(cat.id)}
            style:--c={cat.color}
            title={cat.hint}
            aria-pressed={!hidden.has(cat.id)}
            onclick={() => toggle(cat.id)}
          >
            <span class="dot" aria-hidden="true"></span>
            {cat.label}
            <span class="n">{n}</span>
          </button>
        {/if}
      {/each}
    </div>

    {#if !session.stale && session.checkedText !== null}
      <LanguageSpans text={session.checkedText} spans={session.spans} />
    {/if}
    {#if session.result?.incomplete}
      <p class="note">O texto é grande: o corretor só verificou o começo.</p>
    {/if}
    {#if !session.stale && session.spans.length > 0 && session.spans.every((s) => s.language === null)}
      <p class="note">Nenhuma frase foi verificada: o texto é curto demais para saber o idioma.</p>
    {:else if !session.stale && session.issues.length === 0}
      <p class="ok">Nenhum erro encontrado.</p>
    {:else if !session.stale && shownCount === 0}
      <p class="note">Os erros encontrados estão escondidos pelos filtros.</p>
    {/if}
    <GrammarView {session} {visible} {onword} />
  {:else if shortcut}
    <p class="note howto">
      Dica: selecione um texto em qualquer programa e aperte {shortcut} para corrigir num popup.
    </p>
  {/if}

  <MonitorPanel />

  <CorrectionHistory {onword} />

  <details class="card">
    <summary>Dicionário pessoal e regras desligadas</summary>
    <p class="note">Palavras aqui não são marcadas como erro de ortografia (nomes, termos técnicos).</p>
    <form class="add" onsubmit={addWord}>
      <input bind:value={newWord} placeholder="Nova palavra" aria-label="Nova palavra" spellcheck="false" />
      <button type="submit" disabled={!newWord.trim()}>Adicionar</button>
    </form>
    {#if grammarInfo.personal.words.length > 0}
      <ul class="words">
        {#each grammarInfo.personal.words as w (w)}
          <li>
            {w}
            <button type="button" aria-label={`Tirar ${w}`} onclick={() => grammarSetWord(w, false)}>✕</button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if grammarInfo.personal.disabled_rules.length > 0}
      <h4>Regras desligadas</h4>
      <ul class="rules">
        {#each grammarInfo.personal.disabled_rules as r (r.id)}
          <li>
            <span>{r.description || r.id}</span>
            <button type="button" class="link" onclick={() => grammarSetRule(r.id, r.description, false)}
              >Religar</button
            >
          </li>
        {/each}
      </ul>
    {/if}
  </details>

  <details class="card">
    <summary>Pacote do corretor</summary>
    <p class="note">
      LanguageTool {status.install?.version ?? ""} em <code>{status.install?.root}</code>
      {#if status.install?.java}com Java próprio{:else}com o Java do sistema{/if}.
      {#if status.start_ms}Abriu em {formatMillis(status.start_ms)}.{/if}
    </p>
    <div class="row">
      <button type="button" onclick={() => grammarInstall()}>Baixar de novo</button>
      <button type="button" class="danger" class:confirming={confirmingUninstall} onclick={uninstall}
        >{confirmingUninstall ? "Clique de novo para apagar" : "Apagar o pacote"}</button
      >
    </div>
  </details>
{/if}

<style>
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 0.8rem;
    margin-bottom: 0.8rem;
  }
  h2 {
    margin: 0;
    font-size: 1.2rem;
    flex: 1;
  }
  h3 {
    margin: 0 0 0.5rem;
    font-size: 1rem;
  }
  h4 {
    margin: 0.8rem 0 0.3rem;
    font-size: 0.9rem;
  }
  select,
  input,
  textarea {
    font: inherit;
    color: inherit;
    background: transparent;
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 6px;
    padding: 0.3rem 0.5rem;
  }
  select option,
  select optgroup {
    color: initial;
  }
  textarea {
    width: 100%;
    box-sizing: border-box;
    resize: vertical;
    line-height: 1.5;
    padding: 0.6rem 0.75rem;
    position: relative;
    display: block;
    scrollbar-gutter: stable;
  }
  .editor {
    position: relative;
  }
  /* Cópia do texto atrás da caixa, com as letras invisíveis e só as marcas
     visíveis; a caixa por cima é transparente. */
  .backdrop {
    position: absolute;
    inset: 0;
    overflow: hidden;
    box-sizing: border-box;
    padding: 0.6rem 0.75rem;
    border: 1px solid transparent;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: break-word;
    color: transparent;
    pointer-events: none;
    scrollbar-gutter: stable;
  }
  .backdrop mark {
    color: transparent;
    background: none;
  }
  textarea:focus,
  input:focus,
  select:focus {
    outline: none;
    border-color: #2f6fde;
  }
  button {
    font: inherit;
    color: inherit;
    background: color-mix(in srgb, currentColor 7%, transparent);
    border: 1px solid color-mix(in srgb, currentColor 15%, transparent);
    border-radius: 6px;
    padding: 0.3rem 0.8rem;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  button.primary {
    color: #fff;
    background: #2f6fde;
    border-color: #2f6fde;
  }
  button.danger.confirming {
    color: #fff;
    background: #c62828;
    border-color: #c62828;
  }
  button.link {
    background: none;
    border: none;
    padding: 0;
    text-decoration: underline;
    opacity: 0.75;
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    margin: 0.5rem 0 0.8rem;
  }
  .meta {
    margin-left: auto;
    font-size: 0.8rem;
    opacity: 0.6;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin-bottom: 0.7rem;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.85rem;
    border-radius: 999px;
    padding: 0.15rem 0.65rem;
    border-color: color-mix(in srgb, var(--c) 50%, transparent);
    background: color-mix(in srgb, var(--c) 10%, transparent);
  }
  .chip.off {
    opacity: 0.45;
    background: none;
    text-decoration: line-through;
  }
  .chip .dot {
    width: 0.55rem;
    height: 0.55rem;
    border-radius: 50%;
    background: var(--c);
  }
  .chip .n {
    font-weight: 600;
  }
  .card {
    border: 1px solid color-mix(in srgb, currentColor 12%, transparent);
    border-radius: 10px;
    padding: 0.8rem 1rem;
    margin-top: 1rem;
  }
  summary {
    cursor: pointer;
    font-weight: 600;
  }
  progress {
    width: 100%;
    margin: 0.3rem 0 0.7rem;
  }
  .note {
    opacity: 0.7;
    font-size: 0.9rem;
  }
  .howto {
    margin-top: 1rem;
  }
  .ok {
    color: #2e7d32;
    font-weight: 600;
  }
  .error {
    color: #c62828;
  }
  .error-box {
    border: 1px solid #c62828;
    border-radius: 8px;
    padding: 0.5rem 0.8rem;
    margin-bottom: 0.8rem;
    white-space: pre-wrap;
    font-size: 0.85rem;
  }
  .error-box p {
    margin: 0 0 0.4rem;
  }
  .add,
  .row {
    display: flex;
    gap: 0.4rem;
  }
  .words {
    list-style: none;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .words li {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    border: 1px solid color-mix(in srgb, currentColor 15%, transparent);
    border-radius: 999px;
    padding: 0.1rem 0.25rem 0.1rem 0.65rem;
    font-size: 0.85rem;
  }
  .words button {
    border: none;
    background: none;
    padding: 0 0.3rem;
    opacity: 0.6;
  }
  .rules {
    padding-left: 1.1rem;
    font-size: 0.9rem;
  }
  .rules li {
    display: flex;
    gap: 0.6rem;
    justify-content: space-between;
  }
  code {
    font-size: 0.8rem;
    overflow-wrap: anywhere;
  }
</style>
