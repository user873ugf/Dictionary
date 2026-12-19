<script lang="ts">
  // Texto com os erros sublinhados (cor por tipo) e a lista de erros com as
  // sugestões. Clicar num trecho marcado seleciona o erro na lista.
  import type { CheckSession } from "../checker.svelte";
  import { categoryInfo, segments, type GrammarIssue } from "../grammar";

  interface Props {
    session: CheckSession;
    /** Filtro de categorias. */
    visible?: (issue: GrammarIssue) => boolean;
    compact?: boolean;
    /** Mostrar o texto marcado (a aba Corrigir mostra; o popup também). */
    showText?: boolean;
    /** Abre a palavra no dicionário. */
    onword?: (word: string) => void;
  }

  let { session, visible = () => true, compact = false, showText = true, onword }: Props = $props();

  const parts = $derived(
    session.stale ? [] : segments(session.text, session.issues, visible),
  );
  const list = $derived(
    session.issues
      .map((issue, index) => ({ issue, index }))
      .filter(({ issue }) => visible(issue))
      .sort((a, b) => a.issue.offset - b.issue.offset),
  );

  let cards = $state<Record<number, HTMLElement>>({});

  function select(index: number) {
    session.selected = index;
    queueMicrotask(() => cards[index]?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
  }

  /** Erro de uma palavra ou expressão curta, que vale abrir no dicionário. */
  function lookupable(issue: GrammarIssue): boolean {
    if (!["spelling", "confused_words", "grammar"].includes(issue.category)) return false;
    const words = issue.error.trim().split(/\s+/);
    return /^[\p{L}'’-]+(\s[\p{L}'’-]+)?$/u.test(issue.error.trim()) && words.length <= 2;
  }
</script>

{#if showText && !session.stale && session.checkedText}
  <div class="text" class:compact>
    {#each parts as part, i (i)}
      {#if part.issue === null}{part.text}{:else}
        {@const issue = session.issues[part.issue]}
        <button
          type="button"
          class="mark"
          class:selected={session.selected === part.issue}
          style:--c={categoryInfo(issue.category).color}
          title={issue.short_message ?? issue.message}
          onclick={() => select(part.issue!)}>{part.text}</button
        >
      {/if}
    {/each}
  </div>
{/if}

{#if list.length > 0}
  <ul class="issues" class:compact>
    {#each list as { issue, index } (index)}
      {@const cat = categoryInfo(issue.category)}
      <li
        bind:this={cards[index]}
        class:selected={session.selected === index}
        style:--c={cat.color}
      >
        <button type="button" class="head" onclick={() => select(index)}>
          <span class="dot" aria-hidden="true"></span>
          <span class="cat">{cat.label}</span>
          {#if issue.short_message}<span class="short">· {issue.short_message}</span>{/if}
        </button>
        <p class="message">{issue.message}</p>
        <div class="fix">
          <span class="error">{issue.error}</span>
          {#if issue.replacements.length > 0}
            <span class="arrow" aria-hidden="true">→</span>
            {#each issue.replacements.slice(0, compact ? 4 : 8) as r (r)}
              <button
                type="button"
                class="replacement"
                disabled={session.stale}
                title="Aplicar"
                onclick={() => session.replace(index, r)}>{r === "" ? "(apagar)" : r}</button
              >
            {/each}
          {/if}
        </div>
        <div class="actions">
          <button type="button" onclick={() => session.ignore(index)}>Ignorar</button>
          {#if issue.category === "spelling"}
            <button
              type="button"
              title="Não marcar mais esta palavra"
              onclick={() => session.addWord(index)}>Adicionar ao dicionário pessoal</button
            >
          {:else}
            <button
              type="button"
              title={`Desligar a regra "${issue.rule}"`}
              onclick={() => session.disableRule(index)}>Desligar regra</button
            >
          {/if}
          {#if onword && lookupable(issue)}
            <button type="button" onclick={() => onword(issue.error.trim())}>Ver no dicionário</button>
            {#if issue.replacements[0] && lookupable({ ...issue, error: issue.replacements[0] })}
              <button type="button" onclick={() => onword(issue.replacements[0].trim())}
                >Ver “{issue.replacements[0].trim()}”</button
              >
            {/if}
          {/if}
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    line-height: 1.7;
    padding: 0.7rem 0.85rem;
    border: 1px solid color-mix(in srgb, currentColor 12%, transparent);
    border-radius: 8px;
    margin: 0 0 0.8rem;
  }
  .text.compact {
    padding: 0.5rem 0.6rem;
    max-height: 9.5rem;
    overflow: auto;
  }
  .mark {
    font: inherit;
    color: inherit;
    background: color-mix(in srgb, var(--c) 12%, transparent);
    border: none;
    border-bottom: 2px solid var(--c);
    border-radius: 2px;
    padding: 0;
    cursor: pointer;
    white-space: pre-wrap;
  }
  .mark:hover,
  .mark.selected {
    background: color-mix(in srgb, var(--c) 28%, transparent);
  }
  .issues {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .issues li {
    border: 1px solid color-mix(in srgb, currentColor 10%, transparent);
    border-left: 4px solid var(--c);
    border-radius: 8px;
    padding: 0.5rem 0.7rem;
  }
  .issues li.selected {
    border-color: var(--c);
    background: color-mix(in srgb, var(--c) 6%, transparent);
  }
  .issues.compact li {
    padding: 0.4rem 0.55rem;
    font-size: 0.9rem;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font: inherit;
    font-size: 0.8rem;
    color: inherit;
    background: none;
    border: none;
    padding: 0;
    cursor: pointer;
    opacity: 0.85;
  }
  .dot {
    width: 0.55rem;
    height: 0.55rem;
    border-radius: 50%;
    background: var(--c);
  }
  .cat {
    font-weight: 600;
    color: var(--c);
  }
  .message {
    margin: 0.25rem 0 0.35rem;
  }
  .fix {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }
  .error {
    text-decoration: line-through;
    text-decoration-color: var(--c);
    opacity: 0.8;
    white-space: pre-wrap;
  }
  .arrow {
    opacity: 0.5;
  }
  .replacement {
    font: inherit;
    font-weight: 600;
    color: #fff;
    background: #2f6fde;
    border: none;
    border-radius: 6px;
    padding: 0.1rem 0.5rem;
    cursor: pointer;
    white-space: pre-wrap;
  }
  .replacement:hover:not(:disabled) {
    background: #2459b8;
  }
  .replacement:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem 0.8rem;
    margin-top: 0.35rem;
  }
  .actions button {
    font: inherit;
    font-size: 0.8rem;
    color: inherit;
    background: none;
    border: none;
    padding: 0;
    cursor: pointer;
    opacity: 0.65;
    text-decoration: underline;
    text-decoration-color: color-mix(in srgb, currentColor 30%, transparent);
  }
  .actions button:hover {
    opacity: 1;
  }
</style>
