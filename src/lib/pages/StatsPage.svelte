<script lang="ts">
  // Estatísticas do histórico: palavras mais buscadas, classe gramatical,
  // traduções mais frequentes e os erros do corretor (por tipo, os mais
  // comuns e a evolução no tempo).
  import { getStats, type Stats } from "../api";
  import ExportPanel from "../components/ExportPanel.svelte";
  import {
    errorCategoryLabel,
    percent,
    periodStart,
    posLabel,
  } from "../format";
  import { library } from "../library.svelte";
  import { categoryKey, ERROR_CATEGORIES, trendBuckets } from "../stats";

  interface Props {
    onopen: (text: string) => void;
    /** Abre a aba Baralhos. */
    ondecks?: () => void;
  }

  let { onopen, ondecks }: Props = $props();
  let exporting = $state(false);

  const PERIODS: { days: number | null; label: string }[] = [
    { days: 7, label: "7 dias" },
    { days: 30, label: "30 dias" },
    { days: 365, label: "12 meses" },
    { days: null, label: "Tudo" },
  ];

  let days = $state<number | null>(30);
  let stats = $state<Stats | null>(null);
  let error = $state<string | null>(null);

  const tzOffsetMin = -new Date().getTimezoneOffset();

  let seq = 0;
  $effect(() => {
    void library.history; // recarrega quando o histórico muda
    const since = periodStart(days);
    const bucketDays = days !== null && days <= 31 ? 1 : 7;
    const mine = ++seq;
    getStats({ since, tz_offset_min: tzOffsetMin, limit: 10, bucket_days: bucketDays })
      .then((s) => {
        if (mine !== seq) return;
        stats = s;
        error = null;
      })
      .catch((e) => (error = String(e)));
  });

  const posTotal = $derived(stats?.parts_of_speech.reduce((n, p) => n + p.count, 0) ?? 0);
  const errorTotal = $derived(stats?.totals.corrections ?? 0);
  const topWordMax = $derived(stats?.top_words[0]?.count ?? 0);

  const trend = $derived.by(() => {
    if (!stats || stats.error_trend.length === 0) return null;
    const since = periodStart(days) ?? stats.first_at ?? Date.now();
    const bucketDays = days !== null && days <= 31 ? 1 : 7;
    return trendBuckets(stats.error_trend, since, Date.now(), tzOffsetMin, bucketDays);
  });
  const trendMax = $derived(trend ? Math.max(1, ...trend.map((b) => b.total)) : 1);
  const trendCategories = $derived(
    ERROR_CATEGORIES.filter((c) => stats?.error_categories.some((e) => categoryKey(e.label) === c)),
  );

  function bucketLabel(start: number, bucketDays: number): string {
    const d = new Date(start);
    const date = d.toLocaleDateString("pt-BR", { day: "numeric", month: "short" });
    return bucketDays === 1 ? date : `semana de ${date}`;
  }
</script>

<div class="bar-top">
  <div class="periods" role="group" aria-label="Período">
    {#each PERIODS as p (p.label)}
      <button type="button" class:active={days === p.days} aria-pressed={days === p.days} onclick={() => (days = p.days)}
        >{p.label}</button
      >
    {/each}
  </div>
  <button
    type="button"
    class="export"
    aria-expanded={exporting}
    title="Exportar palavras, traduções, favoritos e erros como flashcards (CSV para o Anki) ou guardar como baralho"
    onclick={() => (exporting = !exporting)}>Exportar</button
  >
</div>

{#if exporting}
  <ExportPanel
    since={periodStart(days)}
    periodLabel={PERIODS.find((p) => p.days === days)?.label ?? ""}
    onclose={() => (exporting = false)}
    {ondecks}
  />
{/if}

{#if error}
  <p class="error">{error}</p>
{/if}

{#if stats}
  <div class="tiles">
    <div class="tile">
      <span class="value">{stats.totals.lookups}</span>
      <span class="label">buscas no dicionário</span>
    </div>
    <div class="tile">
      <span class="value">{stats.totals.translations}</span>
      <span class="label">traduções</span>
    </div>
    <div class="tile">
      <span class="value">{stats.totals.distinct_words}</span>
      <span class="label">palavras diferentes</span>
    </div>
    <div class="tile">
      <span class="value">{stats.totals.corrections}</span>
      <span class="label">
        erros apontados{#if stats.totals.corrections > 0}, {stats.totals.accepted_corrections} corrigidos{/if}
      </span>
    </div>
  </div>

  <div class="grid">
    <section class="card">
      <h3>Palavras mais buscadas</h3>
      {#if stats.top_words.length === 0}
        <p class="note">Nenhuma palavra neste período.</p>
      {:else}
        <ol class="bars">
          {#each stats.top_words as w (w.text)}
            <li title="{w.text}: {w.count} {w.count === 1 ? 'vez' : 'vezes'}">
              <button type="button" class="name" onclick={() => onopen(w.text)}>
                {w.text}
                {#if w.lemma && w.lemma.toLowerCase() !== w.text.toLowerCase()}<span class="sub">→ {w.lemma}</span>{/if}
                {#if w.pos}<span class="sub">{posLabel(w.pos)}</span>{/if}
              </button>
              <span class="track"><span class="bar" style:width="{(w.count / topWordMax) * 100}%"></span></span>
              <span class="num">{w.count}</span>
            </li>
          {/each}
        </ol>
      {/if}
    </section>

    <section class="card">
      <h3>Classe gramatical das palavras buscadas</h3>
      {#if stats.parts_of_speech.length === 0}
        <p class="note">Ainda sem palavras com classe conhecida neste período.</p>
      {:else}
        <ol class="bars">
          {#each stats.parts_of_speech as p (p.label)}
            <li title="{posLabel(p.label)}: {p.count} ({percent(p.count, posTotal)})">
              <span class="name">{posLabel(p.label)}</span>
              <span class="track"><span class="bar" style:width="{(p.count / posTotal) * 100}%"></span></span>
              <span class="num">{percent(p.count, posTotal)}</span>
            </li>
          {/each}
        </ol>
      {/if}
    </section>

    <section class="card wide">
      <h3>Traduções mais frequentes</h3>
      {#if stats.top_translations.length === 0}
        <p class="note">Nenhuma tradução neste período.</p>
      {:else}
        <ol class="list">
          {#each stats.top_translations as t (t.text)}
            <li>
              <button type="button" class="name" class:sentence={!t.is_word} onclick={() => onopen(t.text)}>
                {t.text}{#if t.result}<span class="sub"> → {t.result}</span>{/if}
              </button>
              <span class="num">×{t.count}</span>
            </li>
          {/each}
        </ol>
      {/if}
    </section>

    <section class="card">
      <h3>Erros por tipo</h3>
      {#if stats.error_categories.length === 0}
        <p class="note">Nenhum erro guardado neste período. Os erros do corretor aparecem aqui.</p>
      {:else}
        <ol class="bars">
          {#each stats.error_categories as c (c.label)}
            <li title="{errorCategoryLabel(c.label)}: {c.count} ({percent(c.count, errorTotal)})">
              <span class="name"><span class="swatch cat-{categoryKey(c.label)}"></span>{errorCategoryLabel(c.label)}</span>
              <span class="track"><span class="bar cat-{categoryKey(c.label)}" style:width="{(c.count / errorTotal) * 100}%"></span></span>
              <span class="num">{c.count}</span>
            </li>
          {/each}
        </ol>
      {/if}
    </section>

    <section class="card">
      <h3>Erros mais comuns</h3>
      {#if stats.top_errors.length === 0}
        <p class="note">Nenhum erro guardado neste período.</p>
      {:else}
        <ol class="list">
          {#each stats.top_errors as e (`${e.text}|${e.rule}`)}
            <li title={e.message ?? ""}>
              <span class="name">
                <s>{e.text}</s>{#if e.correction}<span class="sub"> → {e.correction}</span>{/if}
                <span class="sub">{errorCategoryLabel(e.category)}</span>
              </span>
              <span class="num">×{e.count}</span>
            </li>
          {/each}
        </ol>
      {/if}
    </section>

    {#if trend}
      <section class="card wide">
        <h3>Evolução dos erros {trend[0]?.days === 1 ? "por dia" : "por semana"}</h3>
        <div class="legend">
          {#each trendCategories as c (c)}
            <span><span class="swatch cat-{c}"></span>{errorCategoryLabel(c)}</span>
          {/each}
        </div>
        <div class="columns" style:--n={trend.length}>
          {#each trend as b (b.start)}
            <div
              class="column"
              title="{bucketLabel(b.start, b.days)}: {b.total} {b.total === 1 ? 'erro' : 'erros'}{b.parts
                .map((p) => `\n${errorCategoryLabel(p.category)}: ${p.count}`)
                .join('')}"
            >
              <div class="stack" style:height="{(b.total / trendMax) * 100}%">
                {#each b.parts as p (p.category)}
                  <span class="seg cat-{p.category}" style:flex-grow={p.count}></span>
                {/each}
              </div>
            </div>
          {/each}
        </div>
        <div class="axis">
          <span>{bucketLabel(trend[0].start, trend[0].days)}</span>
          <span>máx. {trendMax}</span>
          <span>{bucketLabel(trend[trend.length - 1].start, trend[0].days)}</span>
        </div>
      </section>
    {/if}
  </div>
  {#if stats.first_at}
    <p class="note small">
      Histórico guardado desde {new Date(stats.first_at).toLocaleDateString("pt-BR")}. Limpar o histórico também
      zera estas estatísticas.
    </p>
  {/if}
{/if}

<style>
  :global(:root) {
    --cat-spelling: #257de0;
    --cat-grammar: #f47230;
    --cat-punctuation: #00b894;
    --cat-typography: #f2a600;
    --cat-confused_words: #ee7fac;
    --cat-style: #008a17;
    --cat-other: #6a4ce2;
    --bar: #257de0;
  }
  @media (prefers-color-scheme: dark) {
    :global(:root) {
      --cat-spelling: #338ced;
      --cat-grammar: #e76624;
      --cat-punctuation: #00a888;
      --cat-typography: #d28e05;
      --cat-confused_words: #e24d8b;
      --cat-style: #0aac23;
      --cat-other: #9887ef;
      --bar: #338ced;
    }
  }
  .bar-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    margin-bottom: 1rem;
  }
  .periods {
    display: flex;
    gap: 0.25rem;
  }
  .export {
    font: inherit;
    font-size: 0.88rem;
    color: white;
    background: #2f6fde;
    border: 1px solid #2f6fde;
    border-radius: 999px;
    padding: 0.2rem 0.9rem;
    cursor: pointer;
  }
  .periods button {
    font: inherit;
    font-size: 0.88rem;
    color: inherit;
    background: none;
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 999px;
    padding: 0.2rem 0.75rem;
    cursor: pointer;
    opacity: 0.8;
  }
  .periods button.active {
    opacity: 1;
    font-weight: 600;
    border-color: #2f6fde;
    background: color-mix(in srgb, #2f6fde 14%, transparent);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr));
    gap: 0.6rem;
    margin-bottom: 0.8rem;
  }
  .tile {
    background: color-mix(in srgb, currentColor 4%, transparent);
    border-radius: 12px;
    padding: 0.6rem 0.9rem;
    display: flex;
    flex-direction: column;
  }
  .value {
    font-size: 1.6rem;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
  }
  .label {
    font-size: 0.82rem;
    opacity: 0.65;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(18rem, 1fr));
    gap: 0.8rem;
  }
  .card {
    background: color-mix(in srgb, currentColor 4%, transparent);
    border-radius: 12px;
    padding: 0.75rem 1rem;
    min-width: 0;
  }
  .card.wide {
    grid-column: 1 / -1;
  }
  h3 {
    margin: 0 0 0.5rem;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    opacity: 0.6;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .bars li {
    display: grid;
    grid-template-columns: minmax(0, 11rem) 1fr 2.6rem;
    align-items: center;
    gap: 0.6rem;
    padding: 0.12rem 0;
  }
  .list li {
    display: flex;
    align-items: baseline;
    gap: 0.6rem;
    padding: 0.12rem 0;
  }
  .name {
    min-width: 0;
    font: inherit;
    color: inherit;
    text-align: left;
    background: none;
    border: none;
    padding: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .list .name {
    flex: 1;
  }
  button.name {
    cursor: pointer;
  }
  button.name:hover {
    color: #2f6fde;
  }
  .name.sentence {
    font-style: italic;
  }
  .sub {
    font-size: 0.8rem;
    opacity: 0.6;
    margin-left: 0.3rem;
  }
  .track {
    height: 0.6rem;
  }
  .bar {
    display: block;
    height: 100%;
    min-width: 2px;
    border-radius: 0 4px 4px 0;
    background: var(--bar);
  }
  .num {
    font-size: 0.82rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
    opacity: 0.75;
  }
  s {
    text-decoration-color: #ec4647;
  }
  .swatch {
    display: inline-block;
    width: 0.65rem;
    height: 0.65rem;
    border-radius: 3px;
    margin-right: 0.35rem;
    vertical-align: -0.05rem;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 0.9rem;
    font-size: 0.8rem;
    margin-bottom: 0.5rem;
  }
  .columns {
    display: grid;
    grid-template-columns: repeat(var(--n), minmax(0, 1fr));
    align-items: end;
    gap: 2px;
    height: 8rem;
    border-bottom: 1px solid color-mix(in srgb, currentColor 18%, transparent);
  }
  .column {
    height: 100%;
    display: flex;
    align-items: flex-end;
  }
  .column:hover {
    background: color-mix(in srgb, currentColor 6%, transparent);
  }
  .stack {
    width: 100%;
    max-width: 2.2rem;
    margin: 0 auto;
    display: flex;
    flex-direction: column-reverse;
    gap: 2px;
    border-radius: 4px 4px 0 0;
    overflow: hidden;
  }
  .seg {
    flex-basis: 0;
    min-height: 2px;
  }
  .axis {
    display: flex;
    justify-content: space-between;
    font-size: 0.75rem;
    opacity: 0.6;
    margin-top: 0.25rem;
  }
  .cat-spelling {
    background: var(--cat-spelling);
  }
  .cat-grammar {
    background: var(--cat-grammar);
  }
  .cat-punctuation {
    background: var(--cat-punctuation);
  }
  .cat-typography {
    background: var(--cat-typography);
  }
  .cat-confused_words {
    background: var(--cat-confused_words);
  }
  .cat-style {
    background: var(--cat-style);
  }
  .cat-other {
    background: var(--cat-other);
  }
  .note {
    opacity: 0.7;
    font-size: 0.92rem;
    margin: 0.2rem 0;
  }
  .note.small {
    font-size: 0.8rem;
    margin-top: 1rem;
  }
  .error {
    color: #c62828;
  }
</style>
