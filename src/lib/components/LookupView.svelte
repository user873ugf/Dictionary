<script lang="ts">
  // Mostra o resultado de uma consulta ao dicionário (um bloco por idioma).
  // `compact` é o modo do popup: menos acepções e exemplos.
  import type { Entry, LookupResult } from "../api";
  import { languageName, posLabel } from "../format";
  import { entrySpoken } from "../speech";
  import ConjugationView from "./ConjugationView.svelte";
  import SpeakButton from "./SpeakButton.svelte";

  interface Props {
    results: LookupResult[];
    compact?: boolean;
    /** Chamado ao clicar numa sugestão, sinônimo ou lema. */
    onword?: (word: string) => void;
  }

  let { results, compact = false, onword }: Props = $props();

  const maxSenses = $derived(compact ? 4 : 50);
  const maxExamples = $derived(compact ? 1 : 3);
  const showLanguage = $derived(results.length > 1);

  function ipas(e: Entry): string[] {
    const list = e.pronunciations.map((p) => p.ipa).filter((x): x is string => !!x);
    return [...new Set(list)].slice(0, compact ? 1 : 3);
  }

  function translations(e: Entry): string[] {
    return [...new Set(e.translations.map((t) => t.word))].slice(0, compact ? 6 : 20);
  }

  /** Sinônimos do Wiktionary (os do WordNet aparecem por sentido, abaixo). */
  function synonyms(e: Entry): string[] {
    const all = [...e.synonyms, ...e.senses.flatMap((s) => s.synonyms)];
    return [...new Set(all)].slice(0, compact ? 5 : 15);
  }

  function antonyms(e: Entry): string[] {
    const all = [...e.antonyms, ...e.senses.flatMap((s) => s.antonyms)];
    return [...new Set(all)].slice(0, compact ? 4 : 12);
  }

  /** Grupos do WordNet mostrados: no popup, poucos e curtos. */
  function thesaurus(e: Entry) {
    return (e.thesaurus ?? []).slice(0, compact ? 3 : 12).map((g) => ({
      gloss: g.gloss,
      words: g.words.slice(0, compact ? 5 : 12),
    }));
  }
</script>

{#each results as r (r.language)}
  <section class="result">
    {#if showLanguage}
      <h3 class="lang">{languageName(r.language)}</h3>
    {/if}

    {#if r.corrected}
      <p class="note">Mostrando <strong>{r.corrected}</strong> (sem acento no texto buscado).</p>
    {/if}

    {#if r.entries.length === 0}
      <p class="empty">Nada encontrado para “{r.query}”.</p>
      {#if r.suggestions.length > 0}
        <p class="note">
          Você quis dizer:
          {#each r.suggestions as s, i (s.word)}
            {#if i > 0},{/if}
            <button type="button" class="link" onclick={() => onword?.(s.word)}>{s.word}</button>
          {/each}
        </p>
      {/if}
    {/if}

    {#each r.entries.filter((e) => e.is_form_of) as e (e.id)}
      <p class="form-of">
        <strong>{e.word}</strong>
        <span class="pos">{posLabel(e.pos, e.pos_title, r.language)}</span>:
        {e.senses
          .slice(0, 2)
          .map((s) => s.gloss)
          .join("; ")}
      </p>
    {/each}

    {#each r.entries.filter((e) => !e.is_form_of) as e (e.id)}
      <article class="entry">
        <header>
          {#if e.match === "inflection" && onword}
            <button type="button" class="word link" onclick={() => onword?.(e.word)}>{e.word}</button>
          {:else}
            <span class="word">{e.word}</span>
          {/if}
          <span class="pos">{posLabel(e.pos, e.pos_title, r.language)}</span>
          {#each ipas(e) as ipa (ipa)}
            <span class="ipa">{ipa}</span>
          {/each}
          {#if !compact}
            {@const spoken = entrySpoken(e, r.language)}
            {#if spoken?.audioUrl}<SpeakButton {spoken} />{/if}
          {/if}
        </header>

        <ol>
          {#each e.senses.slice(0, maxSenses) as s (s.id)}
            <li>
              {#if s.tags.length > 0}<span class="tags">({s.tags.join(", ")})</span>{/if}
              {s.gloss}
              {#each s.examples.slice(0, maxExamples) as x, i (i)}
                <span class="example">“{x.text}”{#if x.translation}
                    <span class="translation"> {x.translation}</span>{/if}</span>
              {/each}
            </li>
          {/each}
        </ol>
        {#if e.senses.length > maxSenses}
          <p class="note">+{e.senses.length - maxSenses} acepções</p>
        {/if}

        {#if synonyms(e).length > 0}
          <p class="rel">
            <span class="label">Sinônimos:</span>
            {#each synonyms(e) as w, i (w)}
              {#if i > 0},{/if}
              <button type="button" class="link" onclick={() => onword?.(w)}>{w}</button>
            {/each}
          </p>
        {/if}

        {#if thesaurus(e).length > 0}
          <div class="thesaurus">
            <span class="label">{synonyms(e).length > 0 ? "Mais sinônimos, por sentido:" : "Sinônimos, por sentido:"}</span>
            <ul>
              {#each thesaurus(e) as g, gi (gi)}
                <li>
                  {#each g.words as w, i (w)}
                    {#if i > 0},{/if}
                    <button type="button" class="link" onclick={() => onword?.(w)}>{w}</button>
                  {/each}
                  {#if g.gloss}<span class="gloss">({g.gloss})</span>{/if}
                </li>
              {/each}
            </ul>
          </div>
        {/if}

        {#if antonyms(e).length > 0}
          <p class="rel">
            <span class="label">Antônimos:</span>
            {#each antonyms(e) as w, i (w)}
              {#if i > 0},{/if}
              <button type="button" class="link" onclick={() => onword?.(w)}>{w}</button>
            {/each}
          </p>
        {/if}

        {#if translations(e).length > 0}
          <p class="rel">
            <span class="label">{r.language === "en" ? "Em português:" : "Em inglês:"}</span>
            {translations(e).join(", ")}
          </p>
        {/if}

        {#if e.pos === "verb"}
          <ConjugationView language={r.language} lemma={e.word} {compact} />
        {/if}

        {#if !compact && e.etymology}
          <p class="note">{e.etymology}</p>
        {/if}
      </article>
    {/each}
  </section>
{/each}

<style>
  .result + .result {
    margin-top: 0.9rem;
    padding-top: 0.6rem;
    border-top: 1px solid color-mix(in srgb, currentColor 12%, transparent);
  }
  .lang {
    margin: 0 0 0.3rem;
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    opacity: 0.6;
  }
  .entry + .entry {
    margin-top: 0.7rem;
  }
  header {
    display: flex;
    flex-wrap: wrap;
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
  .ipa {
    font-family: "Segoe UI", "Noto Sans", "DejaVu Sans", sans-serif;
    opacity: 0.75;
  }
  ol {
    margin: 0.3rem 0 0;
    padding-left: 1.3rem;
  }
  li {
    margin: 0.15rem 0;
    line-height: 1.4;
  }
  .tags {
    font-size: 0.85em;
    opacity: 0.65;
    margin-right: 0.2rem;
  }
  .example {
    display: block;
    font-style: italic;
    opacity: 0.7;
    font-size: 0.92em;
  }
  .translation {
    font-style: normal;
  }
  .form-of {
    margin: 0 0 0.4rem;
    font-size: 0.9rem;
    opacity: 0.8;
  }
  .rel {
    margin: 0.35rem 0 0;
    font-size: 0.9rem;
  }
  .label {
    opacity: 0.65;
  }
  .thesaurus {
    margin: 0.35rem 0 0;
    font-size: 0.9rem;
  }
  .thesaurus ul {
    margin: 0.15rem 0 0;
    padding-left: 1.1rem;
  }
  .thesaurus li {
    margin: 0.1rem 0;
    line-height: 1.4;
  }
  .gloss {
    opacity: 0.6;
    font-size: 0.92em;
    margin-left: 0.25rem;
  }
  .note {
    margin: 0.3rem 0 0;
    font-size: 0.85rem;
    opacity: 0.7;
  }
  .empty {
    margin: 0;
    font-weight: 600;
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
  .word.link {
    font-size: 1.15rem;
    font-weight: 700;
  }
</style>
