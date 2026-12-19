<script lang="ts">
  // Aba Traduzir: escrever ou colar um texto, ou soltar um arquivo (.txt,
  // .docx, .pdf), e ver a tradução ao lado. Textos longos são traduzidos em
  // partes, com o progresso e um botão para parar.
  import {
    DOCUMENT_EXTENSIONS,
    detectLanguage,
    readDocument,
    saveTranslation,
    translateText,
    type Language,
    type LoadedDocument,
  } from "../api";
  import { notifyTranslation } from "../activity";
  import { chunkText, joinChunks } from "../chunks";
  import { formatMillis, languageName, modelDirName, pairLabel } from "../format";

  /** Texto digitado: espera parar de digitar antes de traduzir. */
  const TYPING_DELAY_MS = 600;
  /** Depois de traduzir o texto digitado, espera isso sem edição para avisar o histórico. */
  const SETTLE_MS = 3000;

  let source = $state("");
  let result = $state("");
  /** Sentido escolhido no ⇄; `null` = detectar pelo texto. */
  let manual = $state<Language | null>(null);
  let detected = $state<Language | null>(null);
  let doc = $state<{ name: string; format: string } | null>(null);
  let busy = $state(false);
  let progress = $state<{ done: number; total: number } | null>(null);
  let error = $state<string | null>(null);
  let missingModel = $state<{ dirs: string[]; dir: string } | null>(null);
  let elapsedMs = $state<number | null>(null);
  let notice = $state<string | null>(null);
  let dragging = $state(false);
  let reading = $state(false);
  let fileInput = $state<HTMLInputElement | null>(null);
  let textarea = $state<HTMLTextAreaElement | null>(null);

  const from = $derived<Language>(manual ?? detected ?? "en");
  const to = $derived<Language>(from === "en" ? "pt" : "en");
  const accept = DOCUMENT_EXTENSIONS.map((e) => `.${e}`).join(",");

  let runSeq = 0;
  let typingTimer: ReturnType<typeof setTimeout> | undefined;
  let settleTimer: ReturnType<typeof setTimeout> | undefined;

  export function focus() {
    textarea?.focus();
  }

  /** Abre um arquivo vindo de fora (soltar na janela fora desta aba). */
  export function openFile(file: File) {
    void loadFile(file);
  }

  function clearTimers() {
    clearTimeout(typingTimer);
    clearTimeout(settleTimer);
  }

  function stop() {
    runSeq++;
    busy = false;
    progress = null;
  }

  function reset() {
    stop();
    clearTimers();
    source = "";
    result = "";
    doc = null;
    manual = null;
    detected = null;
    error = null;
    missingModel = null;
    elapsedMs = null;
    notice = null;
    textarea?.focus();
  }

  async function detect(text: string) {
    const lang = await detectLanguage(text.slice(0, 4000)).catch(() => null);
    detected = lang;
  }

  /** Traduz o texto atual, em partes. */
  async function translate() {
    clearTimers();
    const text = source;
    const seq = ++runSeq;
    error = null;
    missingModel = null;
    notice = null;
    if (!text.trim()) {
      result = "";
      busy = false;
      progress = null;
      return;
    }
    if (manual === null) await detect(text);
    if (seq !== runSeq) return;
    const src = from;
    const chunks = chunkText(text);
    const parts: string[] = [];
    busy = true;
    progress = chunks.length > 1 ? { done: 0, total: chunks.length } : null;
    const start = performance.now();
    try {
      for (const chunk of chunks) {
        if (!chunk.text) {
          parts.push("");
          continue;
        }
        const r = await translateText(chunk.text, src);
        if (seq !== runSeq) return;
        if (r.missing_model) {
          missingModel = { dirs: r.status.searched, dir: modelDirName(r.source, r.target) };
          result = "";
          return;
        }
        if (r.translation == null) {
          error = r.error ?? "A tradução falhou.";
          return;
        }
        parts.push(r.translation);
        result = joinChunks(chunks.slice(0, parts.length), parts);
        if (progress) progress = { done: parts.length, total: chunks.length };
      }
      elapsedMs = performance.now() - start;
      const activity = {
        text,
        result,
        source: src,
        target: src === "en" ? ("pt" as const) : ("en" as const),
        origin: doc ? ("file" as const) : ("translate_tab" as const),
        fileName: doc?.name,
      };
      // Arquivo: registra já. Texto digitado: só se o usuário parar de editar,
      // para o histórico não guardar cada pedaço da digitação.
      if (doc) notifyTranslation(activity);
      else settleTimer = setTimeout(() => notifyTranslation(activity), SETTLE_MS);
    } catch (e) {
      if (seq === runSeq) error = String(e);
    } finally {
      if (seq === runSeq) {
        busy = false;
        progress = null;
      }
    }
  }

  function oninput() {
    clearTimers();
    notice = null;
    if (!source.trim()) {
      stop();
      result = "";
      doc = null;
      manual = null;
      detected = null;
      return;
    }
    typingTimer = setTimeout(() => void translate(), TYPING_DELAY_MS);
  }

  /** ⇄: inverte o sentido. Com um texto digitado já traduzido, troca os
   * textos de lado (a tradução vira o texto de origem), como no DeepL. */
  function swap() {
    const next: Language = to;
    if (!doc && result && !busy) {
      source = result;
      result = "";
    }
    manual = next;
    void translate();
  }

  async function loadFile(file: File) {
    clearTimers();
    stop();
    error = null;
    notice = null;
    reading = true;
    try {
      const loaded: LoadedDocument = await readDocument(file);
      doc = { name: loaded.name || file.name, format: loaded.format };
      source = loaded.text;
      result = "";
      manual = null;
      void translate();
    } catch (e) {
      error = `${file.name}: ${String(e)}`;
    } finally {
      reading = false;
    }
  }

  function onpick(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file) void loadFile(file);
  }

  async function paste() {
    try {
      const text = await navigator.clipboard.readText();
      if (!text.trim()) {
        notice = "A área de transferência não tem texto.";
        return;
      }
      doc = null;
      manual = null;
      source = text;
      void translate();
    } catch {
      notice = "Não deu para ler a área de transferência; clique na caixa e aperte Ctrl+V.";
      textarea?.focus();
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(result);
      notice = "Tradução copiada.";
    } catch (e) {
      error = String(e);
    }
  }

  async function save() {
    try {
      const path = await saveTranslation(doc?.name ?? "tradução", languageName(to).toLowerCase(), result);
      notice = `Salvo em ${path}`;
    } catch (e) {
      error = String(e);
    }
  }

  function hasFiles(e: DragEvent): boolean {
    return [...(e.dataTransfer?.types ?? [])].includes("Files");
  }

  function ondragover(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
    dragging = true;
  }

  function ondragleave(e: DragEvent) {
    // Só ao sair da área toda (não ao passar de um filho para outro).
    if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)) dragging = false;
  }

  function ondrop(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    e.stopPropagation();
    dragging = false;
    const file = e.dataTransfer?.files[0];
    if (file) void loadFile(file);
  }

  const chars = $derived(source.length);
</script>

<section
  class="translate"
  class:dragging
  aria-label="Traduzir texto ou arquivo"
  {ondragover}
  {ondragleave}
  {ondrop}
>
  <header class="bar">
    <span class="lang">{languageName(from)}{#if manual === null && detected}<small>&nbsp;(detectado)</small>{/if}</span>
    <button
      type="button"
      class="swap"
      title="Inverter o sentido da tradução"
      aria-label="Inverter o sentido da tradução"
      disabled={busy && !progress}
      onclick={swap}>⇄</button
    >
    <span class="lang">{languageName(to)}</span>
  </header>

  <div class="panes">
    <div class="pane">
      {#if doc}
        <div class="file">
          <span class="file-icon" aria-hidden="true">{doc.format === "pdf" ? "PDF" : doc.format === "docx" ? "DOCX" : "TXT"}</span>
          <span class="file-name" title={doc.name}>{doc.name}</span>
          <button type="button" class="link" onclick={reset}>Trocar</button>
        </div>
      {/if}
      <textarea
        bind:this={textarea}
        bind:value={source}
        {oninput}
        placeholder="Escreva ou cole um texto, ou solte aqui um arquivo .txt, .docx ou .pdf"
        aria-label="Texto para traduzir"
        spellcheck="false"
      ></textarea>
      <div class="actions">
        <button type="button" class="secondary" onclick={paste}>Colar</button>
        <button type="button" class="secondary" onclick={() => fileInput?.click()} disabled={reading}>
          {reading ? "Lendo…" : "Abrir arquivo…"}
        </button>
        <input bind:this={fileInput} type="file" {accept} hidden onchange={onpick} />
        {#if source}
          <button type="button" class="link" onclick={reset}>Limpar</button>
        {/if}
        <span class="count">{chars.toLocaleString("pt-BR")} caracteres</span>
      </div>
    </div>

    <div class="pane output" aria-live="polite">
      {#if missingModel}
        <div class="message">
          <p class="empty">Modelo de tradução {pairLabel(from, to)} não encontrado.</p>
          <p class="note">
            Converta o modelo como explica o README (seção “Tradutor”) e ponha a pasta
            <code>{missingModel.dir}</code> numa destas pastas:
          </p>
          <ul class="note">
            {#each missingModel.dirs as dir (dir)}<li><code>{dir}</code></li>{/each}
          </ul>
        </div>
      {:else if result}
        <div class="result" class:stale={busy && !progress}>{result}</div>
      {:else if busy}
        <p class="placeholder">Traduzindo…</p>
      {:else}
        <p class="placeholder">A tradução aparece aqui.</p>
      {/if}

      {#if progress}
        <div class="progress">
          <progress max={progress.total} value={progress.done}></progress>
          <span>Parte {Math.min(progress.done + 1, progress.total)} de {progress.total}</span>
          <button type="button" class="link" onclick={stop}>Parar</button>
        </div>
      {/if}

      <div class="actions">
        <button type="button" class="secondary" onclick={copy} disabled={!result || busy}>Copiar</button>
        <button
          type="button"
          class="secondary"
          onclick={save}
          disabled={!result || busy}
          title="Salvar a tradução como .txt na pasta Downloads">Salvar .txt</button
        >
        {#if elapsedMs != null && !busy && result}
          <span class="count">{formatMillis(Math.round(elapsedMs))}</span>
        {/if}
      </div>
    </div>
  </div>

  {#if error}
    <p class="error">{error}</p>
  {/if}
  {#if notice}
    <p class="notice">{notice}</p>
  {/if}

  {#if dragging}
    <div class="drop" aria-hidden="true">Solte o arquivo para traduzir (.txt, .docx ou .pdf)</div>
  {/if}
</section>

<style>
  .translate {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    min-height: calc(100vh - 4.5rem);
  }
  .bar {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 0.6rem;
    font-weight: 600;
  }
  .bar .lang:first-child {
    text-align: right;
  }
  .bar small {
    font-weight: 400;
    opacity: 0.6;
  }
  .swap {
    font: inherit;
    font-size: 1.05rem;
    color: inherit;
    background: none;
    border: 1px solid color-mix(in srgb, currentColor 22%, transparent);
    border-radius: 999px;
    width: 2.4rem;
    height: 2rem;
    cursor: pointer;
  }
  .swap:hover:not(:disabled) {
    border-color: #2f6fde;
  }
  .swap:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .panes {
    flex: 1;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.8rem;
    min-height: 18rem;
  }
  @media (max-width: 760px) {
    .panes {
      grid-template-columns: 1fr;
    }
  }
  .pane {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-width: 0;
    border-radius: 12px;
    padding: 0.75rem;
    background: color-mix(in srgb, currentColor 4%, transparent);
  }
  textarea {
    flex: 1;
    min-height: 14rem;
    resize: none;
    font: inherit;
    font-size: 1.02rem;
    line-height: 1.5;
    color: inherit;
    background: transparent;
    border: none;
    outline: none;
    padding: 0.2rem;
  }
  .output .result {
    flex: 1;
    overflow-y: auto;
    max-height: calc(100vh - 13rem);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 1.02rem;
    line-height: 1.5;
    padding: 0.2rem;
    user-select: text;
  }
  .result.stale {
    opacity: 0.55;
  }
  .placeholder {
    flex: 1;
    margin: 0;
    padding: 0.2rem;
    opacity: 0.5;
  }
  .file {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.9rem;
  }
  .file-icon {
    font-size: 0.65rem;
    font-weight: 700;
    padding: 0.15rem 0.35rem;
    border-radius: 4px;
    background: #2f6fde;
    color: white;
  }
  .file-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .actions {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .secondary {
    font: inherit;
    font-size: 0.9rem;
    padding: 0.35rem 0.75rem;
    border-radius: 8px;
    border: none;
    cursor: pointer;
    background: color-mix(in srgb, currentColor 12%, transparent);
    color: inherit;
  }
  .secondary:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .link {
    font: inherit;
    font-size: 0.9rem;
    color: #2f6fde;
    background: none;
    border: none;
    padding: 0;
    cursor: pointer;
  }
  .count {
    margin-left: auto;
    font-size: 0.8rem;
    opacity: 0.55;
  }
  .progress {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    font-size: 0.85rem;
  }
  .progress progress {
    flex: 1;
  }
  .message .empty {
    margin: 0 0 0.4rem;
    font-weight: 600;
  }
  .note {
    margin: 0.4rem 0 0;
    opacity: 0.7;
    font-size: 0.9rem;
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
    margin: 0;
  }
  .notice {
    margin: 0;
    font-size: 0.9rem;
    opacity: 0.75;
    overflow-wrap: anywhere;
  }
  .drop {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border: 2px dashed #2f6fde;
    border-radius: 14px;
    background: color-mix(in srgb, #2f6fde 12%, var(--surface, transparent));
    font-weight: 600;
    pointer-events: none;
  }
</style>
