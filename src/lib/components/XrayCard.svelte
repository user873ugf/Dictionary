<script lang="ts">
  // Explicação de uma palavra do Raio-X: classe, função, detalhes, a dúvida
  // do analisador e a correção manual.
  import {
    CLASSES,
    FUNCTIONS,
    kindInfo,
    termText,
    type Layer,
    type WordClass,
    type WordFunction,
  } from "../xray";
  import type { XrayRow } from "../xray.svelte";

  type Change = { class?: WordClass; function?: WordFunction };

  interface Props {
    row: XrayRow;
    word: number;
    layer: Layer;
    /** A camada mostra o termo inteiro: a função corrigida é a dele. */
    whole: boolean;
    onselect: (word: number) => void;
    onclose: () => void;
    onword: (word: string) => void;
    oncorrect: (word: number, change: Change | null) => Promise<void>;
  }

  let { row, word, layer, whole, onselect, onclose, onword, oncorrect }: Props = $props();

  let editing = $state(false);
  let saving = $state(false);
  let error = $state<string | null>(null);

  const result = $derived(row.result!);
  const w = $derived(result.words[word]);
  /** As duas partes de uma contração ("da" = de + a). */
  const parts = $derived(result.words.map((x, i) => ({ x, i })).filter(({ x }) => x.offset === w.offset));
  const written = $derived(row.text.slice(w.offset, w.offset + w.length));
  const term = $derived(w.term === null ? null : result.terms[w.term]);
  const inTerm = $derived(term !== null && term.words.length > 1);
  /** Palavra cuja função o formulário muda. */
  const target = $derived(layer === "function" && whole && term ? term.core : word);
  const targetWord = $derived(result.words[target]);
  const targetLabel = $derived(
    target !== word || (layer === "function" && whole && inTerm)
      ? `Função do termo “${term ? termText(row.text, result, term) : ""}”`
      : `Função de “${w.form}”`,
  );
  const corrected = $derived(w.class_corrected || w.function_corrected || targetWord.function_corrected);
  const lookup = $derived(w.class === "verb" ? w.lemma : w.form);

  async function save(index: number, change: Change | null) {
    saving = true;
    error = null;
    try {
      await oncorrect(index, change);
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  async function undo() {
    if (w.class_corrected || w.function_corrected) await save(word, null);
    if (target !== word && targetWord.function_corrected) await save(target, null);
  }
</script>

<section class="card" style:--c={kindInfo(layer, layer === "class" ? w.class : w.function).color} aria-live="polite">
  <header>
    <h3>{w.form}</h3>
    {#if parts.length > 1}
      <span class="parts">
        “{written}” = {#each parts as { x, i }, n (i)}{#if n > 0}&nbsp;+&nbsp;{/if}<button
            type="button"
            class="part"
            aria-pressed={i === word}
            onclick={() => onselect(i)}>{x.form}</button
          >{/each}
      </span>
    {/if}
    <button type="button" class="close" aria-label="Fechar" onclick={onclose}>✕</button>
  </header>

  <dl>
    <dt>Classe</dt>
    <dd>
      <span class="tag" style:--c={kindInfo("class", w.class).color}>{w.class_name}</span>
      {#if w.class_corrected}<span class="by">corrigida por você</span>
      {:else if w.class_doubt}<span class="doubt">O analisador não tem certeza desta classe.</span>{/if}
      {#if w.details.length > 0}
        <p class="details">{w.details.map(([name, value]) => `${name}: ${value}`).join(" · ")}</p>
      {/if}
    </dd>
    <dt>Função</dt>
    <dd>
      <span class="tag" style:--c={kindInfo("function", w.function).color}>{w.function_name}</span>
      {#if w.function_corrected}<span class="by">corrigida por você</span>{/if}
      {#each w.notes as note (note)}<p>{note}</p>{/each}
      {#if w.function_doubt}<p class="doubt">Dúvida: {w.function_doubt}</p>{/if}
    </dd>
    {#if term && inTerm}
      <dt>Termo</dt>
      <dd>
        “{termText(row.text, result, term)}”
        <span class="tag" style:--c={kindInfo("function", term.function).color}>{term.name}</span>
        {#if term.core !== word}
          <p>
            A palavra principal (o núcleo) é
            <button type="button" class="link" onclick={() => onselect(term.core)}>{result.words[term.core].form}</button>.
          </p>
        {/if}
      </dd>
    {/if}
    {#if (w.class === "verb" || w.class === "adjective") && w.lemma && w.lemma.toLowerCase() !== w.form.toLowerCase()}
      <dt>Forma básica</dt>
      <dd>{w.lemma}</dd>
    {/if}
  </dl>

  <div class="actions">
    <button type="button" onclick={() => onword(lookup)}>Ver “{lookup}” no dicionário</button>
    <button type="button" aria-expanded={editing} onclick={() => (editing = !editing)}>Corrigir</button>
    {#if corrected}
      <button type="button" disabled={saving} onclick={undo}>Desfazer a correção</button>
    {/if}
  </div>

  {#if editing}
    <div class="edit">
      <label>
        Classe de “{w.form}”
        <select
          value={w.class}
          disabled={saving}
          onchange={(e) => save(word, { class: e.currentTarget.value as WordClass })}
        >
          {#each CLASSES as c (c.id)}<option value={c.id}>{c.label}</option>{/each}
        </select>
      </label>
      <label>
        {targetLabel}
        <select
          value={targetWord.function}
          disabled={saving}
          onchange={(e) => save(target, { function: e.currentTarget.value as WordFunction })}
        >
          {#each FUNCTIONS as f (f.id)}<option value={f.id}>{f.label}</option>{/each}
        </select>
      </label>
      <p class="note">A correção fica guardada e volta quando esta mesma frase aparecer de novo.</p>
    </div>
  {/if}
  {#if error}<p class="error">Não deu para guardar a correção: {error}</p>{/if}
</section>

<style>
  .card {
    border: 1px solid color-mix(in srgb, currentColor 14%, transparent);
    border-left: 4px solid var(--c);
    border-radius: 10px;
    padding: 0.8rem 1rem;
    margin: 0.8rem 0;
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 0.8rem;
  }
  h3 {
    margin: 0;
    font-size: 1.25rem;
  }
  button,
  select {
    font: inherit;
    color: inherit;
    background: color-mix(in srgb, currentColor 7%, transparent);
    border: 1px solid color-mix(in srgb, currentColor 15%, transparent);
    border-radius: 6px;
    padding: 0.25rem 0.7rem;
  }
  button {
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  select option {
    color: initial;
  }
  .close {
    margin-left: auto;
    background: none;
    border: none;
    padding: 0.1rem 0.4rem;
    opacity: 0.6;
  }
  .part {
    padding: 0 0.5rem;
  }
  .part[aria-pressed="true"] {
    color: #fff;
    background: #2f6fde;
    border-color: #2f6fde;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.6rem 1rem;
    margin: 0.7rem 0;
  }
  dt {
    opacity: 0.6;
    font-size: 0.9rem;
  }
  dd {
    margin: 0;
  }
  dd p {
    margin: 0.2rem 0 0;
  }
  .tag {
    font-weight: 600;
    border-bottom: 3px solid var(--c);
  }
  .details,
  .note {
    font-size: 0.9rem;
    opacity: 0.75;
  }
  .by {
    margin-left: 0.5rem;
    font-size: 0.8rem;
    color: #2e7d32;
  }
  .doubt {
    font-size: 0.9rem;
    color: #b26a00;
  }
  .actions,
  .edit {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .edit {
    margin-top: 0.8rem;
    gap: 0.6rem 1rem;
  }
  .edit label {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    font-size: 0.9rem;
  }
  .edit .note {
    flex-basis: 100%;
    margin: 0;
  }
  .link {
    background: none;
    border: none;
    padding: 0;
    text-decoration: underline;
  }
  .error {
    color: #c62828;
  }
</style>
