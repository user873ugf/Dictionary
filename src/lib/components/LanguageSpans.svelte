<script lang="ts">
  // Idioma detectado em cada frase (aba Corrigir, com "Detectar idioma").
  // Mostra um resumo ("Português: 2 frases · Inglês: 1") e, aberto, cada
  // frase com o idioma, o motivo e a confiança do detector.
  import { BASIS_LABELS, languageLabel, languageSummary, type LangSpan } from "../grammar";

  interface Props {
    text: string;
    spans: LangSpan[];
  }

  let { text, spans }: Props = $props();

  const summary = $derived(languageSummary(spans));
  const multiple = $derived(summary.filter((s) => s.language !== null).length > 1);
  const skipped = $derived(spans.filter((s) => s.language === null).length);

  function label(language: string | null): string {
    return language === null ? "Não verificadas" : languageLabel(language);
  }

  function plural(n: number): string {
    return `${n} ${n === 1 ? "frase" : "frases"}`;
  }

  function snippet(s: LangSpan): string {
    const t = text.slice(s.offset, s.offset + s.length);
    return t.length > 90 ? `${t.slice(0, 87)}…` : t;
  }
</script>

{#if spans.length > 0 && (multiple || skipped > 0 || spans.length > 1)}
  <details class="langs">
    <summary>
      {#each summary as s, i (s.language ?? "none")}
        {#if i > 0}<span class="sep">·</span>{/if}
        <span class:skipped={s.language === null}>{label(s.language)}: {plural(s.sentences)}</span>
      {/each}
    </summary>
    <ol>
      {#each spans as s (s.offset)}
        <li class:skipped={s.language === null}>
          <span class="text">{snippet(s)}</span>
          <span class="meta">
            {s.language ? languageLabel(s.language) : "—"} · {BASIS_LABELS[s.basis]}
            {#if s.basis !== "only"}· {Math.round(s.confidence * 100)}%{/if}
          </span>
        </li>
      {/each}
    </ol>
    {#if skipped > 0}
      <p class="note">
        Frases curtas demais ou com o idioma incerto não são corrigidas, para não apontar erro de um
        idioma no outro. Escolha o idioma no seletor acima para forçar.
      </p>
    {/if}
  </details>
{/if}

<style>
  .langs {
    margin: 0.6rem 0;
    font-size: 0.9rem;
  }
  summary {
    cursor: pointer;
    opacity: 0.85;
  }
  .sep {
    margin: 0 0.4rem;
    opacity: 0.5;
  }
  .skipped {
    opacity: 0.6;
  }
  ol {
    margin: 0.5rem 0 0;
    padding-left: 1.4rem;
  }
  li {
    margin: 0.3rem 0;
  }
  .text {
    display: block;
  }
  .meta {
    font-size: 0.8rem;
    opacity: 0.7;
  }
  .note {
    font-size: 0.8rem;
    opacity: 0.7;
  }
</style>
