<script lang="ts">
  // Painel bilíngue no estilo do "Dictionary" do DeepL: a palavra, e para
  // cada classe gramatical as traduções (a mais frequente em destaque) e
  // frases de exemplo nos dois idiomas.
  import type { BilingualResult } from "../api";
  import { pickExamples, tagLabels } from "../bilingual";
  import { posLabel } from "../format";

  interface Props {
    results: BilingualResult[];
    compact?: boolean;
    /** Chamado ao clicar no lema de uma flexão. */
    onword?: (word: string) => void;
  }

  let { results, compact = false, onword }: Props = $props();

  const maxTranslations = $derived(compact ? 6 : 20);
  const maxExamples = $derived(compact ? 2 : 4);
</script>

{#each results as r (r.source + r.target)}
  <section class="bilingual">
    {#each r.inflections.slice(0, 1) as inf (inf.lemma)}
      {#if inf.lemma.toLowerCase() !== r.query.toLowerCase()}
        <p class="note">
          <strong>{inf.form}</strong> é forma de
          <button type="button" class="link" onclick={() => onword?.(inf.lemma)}>{inf.lemma}</button>
        </p>
      {/if}
    {/each}

    {#each r.entries as e (e.id)}
      <article class="entry">
        <header>
          <span class="word">{e.word}</span>
          <span class="pos">{posLabel(e.pos, e.pos_title, r.source)}</span>
        </header>

        <ul class="translations">
          {#each e.translations.slice(0, maxTranslations) as t, i (t.word)}
            <li class:main={i === 0} title={t.sense ?? undefined}>
              {t.word}{#each tagLabels(t.tags) as tag (tag)}<span class="tag">{tag}</span>{/each}
            </li>
          {/each}
          {#if e.translations.length > maxTranslations}
            <li class="more">+{e.translations.length - maxTranslations}</li>
          {/if}
        </ul>

        {#each pickExamples(e, maxExamples) as x (x.text)}
          <p class="example">
            <span class="src">{x.text}</span>
            <span class="dst">{x.translation}</span>
          </p>
        {/each}
      </article>
    {/each}
  </section>
{/each}

<style>
  .entry + .entry {
    margin-top: 0.8rem;
    padding-top: 0.6rem;
    border-top: 1px solid color-mix(in srgb, currentColor 8%, transparent);
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
  }
  .word {
    font-size: 1.15rem;
    font-weight: 700;
  }
  .pos {
    font-style: italic;
    opacity: 0.75;
  }
  .translations {
    list-style: none;
    margin: 0.35rem 0 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 0.9rem;
    user-select: text;
  }
  .translations li {
    line-height: 1.4;
  }
  .translations li.main {
    font-weight: 700;
    color: #2f6fde;
  }
  .translations .more {
    opacity: 0.6;
    font-size: 0.85em;
  }
  .tag {
    margin-left: 0.2rem;
    font-size: 0.75em;
    font-weight: normal;
    font-style: italic;
    opacity: 0.65;
  }
  .example {
    margin: 0.35rem 0 0;
    font-size: 0.92em;
    line-height: 1.35;
    user-select: text;
  }
  .example .src {
    display: block;
  }
  .example .dst {
    display: block;
    opacity: 0.7;
  }
  .note {
    margin: 0 0 0.4rem;
    font-size: 0.85rem;
    opacity: 0.8;
  }
  .link {
    font: inherit;
    color: #2f6fde;
    background: none;
    border: none;
    padding: 0;
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
</style>
