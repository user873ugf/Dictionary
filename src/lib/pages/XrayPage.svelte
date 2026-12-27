<script lang="ts">
  // Aba Raio-X: a classe e a função de cada palavra de um texto, com as
  // mesmas marcas do corretor, a explicação ao clicar e a correção manual.
  import { DOCUMENT_EXTENSIONS, readDocument } from "../api";
  import XrayCard from "../components/XrayCard.svelte";
  import { cssText, inlineMarkCss } from "../underline";
  import {
    CLASSES,
    countKinds,
    FUNCTIONS,
    kindInfo,
    kindOf,
    markStyle,
    xrayCancelInstall,
    xrayInstall,
    xrayLanguageName,
    xraySegments,
    xrayUninstall,
    type Kind,
    type Layer,
    type XrayLanguage,
    type XrayPackage,
    type XraySegment,
  } from "../xray";
  import { xrayInfo, XraySession, type XrayRow } from "../xray.svelte";

  interface Props {
    /** Abre a palavra na busca do dicionário. */
    onword: (word: string) => void;
  }

  let { onword }: Props = $props();

  xrayInfo.start();
  const session = new XraySession();

  let language = $state<XrayLanguage | "auto">("auto");
  let layer = $state<Layer>("class");
  /** Na camada Funções, marcar o termo inteiro ("O menino") ou cada palavra. */
  let whole = $state(true);
  let hidden = $state<Set<string>>(new Set());
  let selected = $state<{ row: number; word: number } | null>(null);
  let textarea = $state<HTMLTextAreaElement | null>(null);
  let fileInput = $state<HTMLInputElement | null>(null);
  let card = $state<HTMLElement | null>(null);
  let fileName = $state<string | null>(null);
  let reading = $state(false);
  let fileError = $state<string | null>(null);
  let actionError = $state<string | null>(null);
  let confirming = $state<XrayLanguage | null>(null);

  const accept = DOCUMENT_EXTENSIONS.map((e) => `.${e}`).join(",");
  const status = $derived(xrayInfo.status);
  const anyInstalled = $derived(status?.packages.some((p) => p.installed) ?? false);
  const stale = $derived(session.analyzed !== null && session.analyzed !== session.text);
  const results = $derived(session.rows.flatMap((r) => (r.result ? [r.result] : [])));
  const counts = $derived(countKinds(results, layer, whole));
  const kinds = $derived((layer === "class" ? CLASSES : FUNCTIONS) as Kind[]);
  const segmented = $derived(session.rows.map((r) => (r.result ? xraySegments(r.text, r.result) : [])));
  const selectedRow = $derived(selected ? session.rows[selected.row] : undefined);
  /** O termo da palavra escolhida, para destacar as outras palavras dele. */
  const selectedTerm = $derived(
    selected && layer === "function" && whole ? (selectedRow?.result?.words[selected.word]?.term ?? null) : null,
  );

  export function focus() {
    textarea?.focus();
  }

  export async function openFile(file: File) {
    if (!anyInstalled) return;
    fileError = null;
    reading = true;
    try {
      const doc = await readDocument(file);
      session.reset(doc.text);
      selected = null;
      fileName = doc.name || file.name;
      if (doc.text.trim()) await analyze();
    } catch (e) {
      fileError = `${file.name}: ${String(e)}`;
    } finally {
      reading = false;
    }
  }

  function onpick(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file) void openFile(file);
  }

  async function analyze() {
    if (!session.text.trim()) return;
    selected = null;
    reading = false;
    await session.analyze(language === "auto" ? null : language);
  }

  function clear() {
    session.reset();
    selected = null;
    fileName = null;
    fileError = null;
    textarea?.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      void analyze();
    }
  }

  function setLayer(next: Layer) {
    layer = next;
    hidden = new Set();
  }

  function toggle(id: string) {
    const next = new Set(hidden);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    hidden = next;
  }

  /** Aparência de um trecho; vazia sem marca ou com o tipo escondido. */
  function segmentCss(row: XrayRow, segment: XraySegment): string {
    if (!row.result) return "";
    // Numa contração as duas partes têm marcas diferentes: vale a primeira
    // que estiver visível.
    for (const index of segment.words) {
      const kind = kindOf(row.result, index, layer, whole);
      if (kind === null || hidden.has(kind)) continue;
      const word = row.result.words[index];
      const doubt =
        layer === "class"
          ? word.class_doubt
          : whole && word.term !== null
            ? row.result.words[row.result.terms[word.term].core].function_doubt !== null
            : word.function_doubt !== null;
      return cssText(inlineMarkCss(markStyle(kindInfo(layer, kind).color, doubt)));
    }
    return "";
  }

  function isSelected(row: number, segment: XraySegment): boolean {
    if (selected?.row !== row) return false;
    if (segment.words.includes(selected.word)) return true;
    const words = session.rows[row].result?.words;
    return selectedTerm !== null && segment.words.some((w) => words?.[w].term === selectedTerm);
  }

  function select(row: number, word: number) {
    selected = { row, word };
    queueMicrotask(() => card?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
  }

  async function act(action: Promise<void>) {
    actionError = null;
    try {
      await action;
    } catch (e) {
      actionError = String(e);
    }
  }

  function uninstall(lang: XrayLanguage) {
    if (confirming !== lang) {
      confirming = lang;
      setTimeout(() => (confirming = null), 4000);
      return;
    }
    confirming = null;
    void act(xrayUninstall(lang));
  }

  function size(mb: number): string {
    return mb >= 1000 ? `${(mb / 1000).toFixed(1).replace(".", ",")} GB` : `${mb} MB`;
  }

  const separator = (row: XrayRow, next: XrayRow | undefined) =>
    session.analyzed?.slice(row.offset + row.length, next?.offset ?? undefined) ?? "";
</script>

{#snippet download(p: XrayPackage)}
  {#if status?.installing?.language === p.language}
    <div class="installing">
      <p>
        Baixando {xrayLanguageName(p.language)} · {size(Math.round(status.installing.done / 1e6))} de
        {size(Math.round(status.installing.total / 1e6))}
      </p>
      <progress max={status.installing.total} value={status.installing.done}></progress>
      <button type="button" onclick={() => act(xrayCancelInstall())}>Cancelar</button>
    </div>
  {:else}
    <button
      type="button"
      class="primary"
      disabled={status?.installing != null}
      onclick={() => act(xrayInstall(p.language))}
      >Baixar {xrayLanguageName(p.language)} ({size(p.download_mb)})</button
    >
  {/if}
{/snippet}

<div class="head">
  <h2>Raio-X</h2>
  {#if anyInstalled}
    <select bind:value={language} aria-label="Idioma do texto" onchange={() => session.analyzed && analyze()}>
      <option value="auto">Detectar idioma</option>
      <option value="pt">Português</option>
      <option value="en">Inglês</option>
    </select>
  {/if}
</div>

{#if status === null}
  <p class="note">Carregando…</p>
{:else if !anyInstalled}
  <section class="card">
    <h3>O que cada palavra é e o que ela faz na frase</h3>
    <p>
      Cole, escreva ou abra um texto, e o Raio-X marca a <strong>classe</strong> de cada palavra (substantivo, verbo,
      pronome…) e a <strong>função</strong> dela (sujeito, objeto, adjunto…). Clique numa palavra para ver a explicação.
    </p>
    <p class="note">
      A análise roda no seu computador, sem internet, com um pacote para cada idioma. O download é grande, mas o app o
      reduz enquanto baixa: cada idioma fica com cerca de {status.packages[0]?.disk_mb} MB no disco.
    </p>
    <div class="choices">
      {#each status.packages as p (p.language)}{@render download(p)}{/each}
    </div>
    {#if status.install_error}<p class="error">O download falhou: {status.install_error}</p>{/if}
    {#if actionError}<p class="error">{actionError}</p>{/if}
  </section>
{:else}
  <textarea
    bind:this={textarea}
    bind:value={session.text}
    {onkeydown}
    rows={session.analyzed === null ? 8 : 4}
    placeholder="Escreva, cole ou solte aqui um arquivo e aperte Analisar (Ctrl+Enter)."
    spellcheck="false"
  ></textarea>

  <div class="toolbar">
    <button
      type="button"
      class="primary"
      disabled={!session.text.trim() || session.running || reading}
      onclick={analyze}>{session.running ? "Analisando…" : "Analisar"}</button
    >
    {#if session.running}
      <button type="button" onclick={() => session.stop()}>Parar</button>
    {:else if session.done < session.possible}
      <button type="button" onclick={() => session.resume()}>Continuar</button>
    {/if}
    <button type="button" disabled={reading} onclick={() => fileInput?.click()}
      >{reading && !session.running ? "Abrindo…" : "Abrir arquivo"}</button
    >
    <button type="button" disabled={!session.text} onclick={clear}>Limpar</button>
    <input bind:this={fileInput} type="file" {accept} hidden onchange={onpick} />
    <span class="meta">
      {#if session.rows.length > 1 && session.done < session.possible}
        {session.done} de {session.possible} frases
      {:else if fileName}{fileName}{/if}
    </span>
  </div>
  {#if session.running && session.possible > 1}
    <progress max={session.possible} value={session.done} aria-label="Frases analisadas"></progress>
  {/if}

  {#if fileError}<p class="error">{fileError}</p>{/if}
  {#if session.error}<p class="error">{session.error}</p>{/if}
  {#if actionError}<p class="error">{actionError}</p>{/if}

  {#if session.rows.length > 0}
    <div class="layers">
      <div class="tabs" role="group" aria-label="O que marcar">
        <button type="button" aria-pressed={layer === "class"} onclick={() => setLayer("class")}>Classes</button>
        <button type="button" aria-pressed={layer === "function"} onclick={() => setLayer("function")}>Funções</button>
      </div>
      {#if layer === "function"}
        <label><input type="checkbox" bind:checked={whole} onchange={() => (hidden = new Set())} /> Marcar o termo inteiro</label>
      {/if}
    </div>

    <div class="legend" role="group" aria-label="Legenda">
      {#each kinds as kind (kind.id)}
        {@const n = counts.get(kind.id) ?? 0}
        {#if n > 0}
          <button
            type="button"
            class="chip"
            class:off={hidden.has(kind.id)}
            style:--c={kind.color}
            title={kind.hint}
            aria-pressed={!hidden.has(kind.id)}
            onclick={() => toggle(kind.id)}
          >
            <span class="dot" aria-hidden="true"></span>
            {kind.label}
            <span class="n">{n}</span>
          </button>
        {/if}
      {/each}
    </div>

    {#if stale}<p class="note">O texto mudou depois da análise. Aperte Analisar para atualizar.</p>{/if}
    {#each session.missing as lang (lang)}
      {@const p = status.packages.find((x) => x.language === lang)}
      {#if p}
        <div class="missing">
          <p>Há frases em {xrayLanguageName(lang)}, e o pacote desse idioma ainda não foi baixado.</p>
          {@render download(p)}
        </div>
      {/if}
    {/each}

    <div class="text">
      {#each session.rows as row, r (r)}
        {#if row.result}
          {#each segmented[r] as segment (segment.start)}
            {#if segment.words.length === 0 || row.result.words[segment.words[0]].class === "punctuation"}{segment.text}{:else}<button
                type="button"
                class="word"
                class:selected={isSelected(r, segment)}
                style={segmentCss(row, segment)}
                onclick={() => select(r, segment.words[0])}>{segment.text}</button
              >{/if}
          {/each}
        {:else}<span class="waiting">{row.text}</span>{/if}{separator(row, session.rows[r + 1])}
      {/each}
    </div>
    <p class="note small">Linha tracejada: o analisador não tem certeza. Clique numa palavra para ver a explicação.</p>

    {#if selected && selectedRow?.result?.words[selected.word]}
      <div bind:this={card}>
        <XrayCard
          row={selectedRow}
          word={selected.word}
          {layer}
          {whole}
          onselect={(word) => selected && select(selected.row, word)}
          onclose={() => (selected = null)}
          {onword}
          oncorrect={(word, change) => session.correct(selected!.row, word, change)}
        />
      </div>
    {/if}
  {/if}

  <details class="card">
    <summary>Pacotes do Raio-X</summary>
    {#each status.packages as p (p.language)}
      <div class="package">
        <span class="name">{xrayLanguageName(p.language)}</span>
        {#if p.installed}
          <span class="note">baixado, {size(p.disk_mb)}</span>
          <button type="button" class:confirming={confirming === p.language} onclick={() => uninstall(p.language)}
            >{confirming === p.language ? "Clique de novo para apagar" : "Apagar"}</button
          >
        {:else}{@render download(p)}{/if}
      </div>
    {/each}
    {#if status.install_error}<p class="error">O download falhou: {status.install_error}</p>{/if}
    <p class="note small">
      Modelos do COMBO-NLP (CLARIN-PL), treinados nos corpora Porttinari (CC BY 4.0) e English Web Treebank (CC BY-SA
      4.0).
    </p>
  </details>
{/if}

<style>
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
  select,
  textarea {
    font: inherit;
    color: inherit;
    background: transparent;
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 6px;
    padding: 0.3rem 0.5rem;
  }
  select option {
    color: initial;
  }
  textarea {
    display: block;
    width: 100%;
    resize: vertical;
    padding: 0.6rem 0.75rem;
  }
  textarea:focus,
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
  button.confirming {
    color: #fff;
    background: #c62828;
    border-color: #c62828;
  }
  .choices,
  .toolbar,
  .layers,
  .legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
  .toolbar {
    margin: 0.5rem 0 0.8rem;
  }
  .meta {
    margin-left: auto;
    font-size: 0.8rem;
    opacity: 0.6;
    overflow-wrap: anywhere;
  }
  progress {
    width: 100%;
  }
  .installing {
    flex: 1 1 100%;
  }
  .installing p {
    margin: 0;
  }
  .layers {
    gap: 0.9rem;
    margin: 1rem 0 0.6rem;
  }
  .layers label {
    font-size: 0.9rem;
    cursor: pointer;
  }
  .tabs {
    display: inline-flex;
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 8px;
    overflow: hidden;
  }
  .tabs button {
    border: none;
    border-radius: 0;
    background: none;
  }
  .tabs button[aria-pressed="true"] {
    color: #fff;
    background: #2f6fde;
  }
  .legend {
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
  .dot {
    width: 0.55rem;
    height: 0.55rem;
    border-radius: 50%;
    background: var(--c);
  }
  .n {
    font-weight: 600;
  }
  .text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 1.1rem;
    line-height: 2;
    padding: 0.7rem 0.85rem;
    border: 1px solid color-mix(in srgb, currentColor 12%, transparent);
    border-radius: 8px;
    max-height: 60vh;
    overflow-y: auto;
  }
  .word {
    display: inline;
    background: none;
    border: none;
    border-radius: 2px;
    padding: 0;
    white-space: pre-wrap;
  }
  .word:hover,
  .word:focus-visible {
    outline: 1px solid color-mix(in srgb, currentColor 45%, transparent);
  }
  .word.selected {
    outline: 2px solid color-mix(in srgb, currentColor 70%, transparent);
  }
  .waiting {
    opacity: 0.45;
  }
  .missing,
  .card {
    border: 1px solid color-mix(in srgb, currentColor 12%, transparent);
    border-radius: 10px;
    padding: 0.8rem 1rem;
    margin: 1rem 0;
  }
  .missing p {
    margin: 0 0 0.5rem;
  }
  summary {
    cursor: pointer;
    font-weight: 600;
  }
  .package {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.7rem;
    margin-top: 0.7rem;
  }
  .package .name {
    text-transform: capitalize;
    min-width: 6rem;
  }
  .note {
    opacity: 0.7;
    font-size: 0.9rem;
  }
  .small {
    font-size: 0.8rem;
  }
  .error {
    color: #c62828;
  }
</style>
