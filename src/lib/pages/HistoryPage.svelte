<script lang="ts">
  // Histórico: buscas no dicionário, traduções e erros do corretor, agrupados
  // por dia, com filtro por tipo. A subpágina Estatísticas mostra o resumo.
  import {
    clearHistory,
    getHistory,
    removeHistory,
    type HistoryItem,
    type HistoryKind,
  } from "../api";
  import FavoriteButton from "../components/FavoriteButton.svelte";
  import {
    errorCategoryLabel,
    groupByDay,
    historyKindLabel,
    originLabel,
    timeLabel,
  } from "../format";
  import { library } from "../library.svelte";
  import DecksPage from "./DecksPage.svelte";
  import StatsPage from "./StatsPage.svelte";

  interface Props {
    onopen: (text: string) => void;
    /** Histórico desligado nas configurações. */
    disabled?: boolean;
    onsettings?: () => void;
  }

  let { onopen, disabled = false, onsettings }: Props = $props();

  let view = $state<"list" | "stats" | "decks">("list");
  let kind = $state<HistoryKind | null>(null);
  let filter = $state("");
  let confirming = $state(false);
  let items = $state<HistoryItem[]>([]);
  let loaded = $state(false);

  const KINDS: { kind: HistoryKind | null; label: string }[] = [
    { kind: null, label: "Tudo" },
    { kind: "lookup", label: "Dicionário" },
    { kind: "translation", label: "Tradução" },
    { kind: "correction", label: "Correção" },
  ];

  // Recarrega ao trocar o filtro e quando o histórico muda (library-changed).
  let seq = 0;
  $effect(() => {
    void library.history;
    const k = kind;
    const f = filter;
    const mine = ++seq;
    getHistory(k, f).then((list) => {
      if (mine !== seq) return;
      items = list;
      loaded = true;
    });
  });

  const groups = $derived(groupByDay(items, (h) => h.at));
  const empty = $derived(loaded && items.length === 0 && filter.trim() === "");

  const clearLabel = $derived(
    kind === null
      ? "Limpar histórico"
      : kind === "lookup"
        ? "Limpar buscas"
        : kind === "translation"
          ? "Limpar traduções"
          : "Limpar correções",
  );

  async function clearAll() {
    if (!confirming) {
      confirming = true;
      setTimeout(() => (confirming = false), 4000);
      return;
    }
    confirming = false;
    await clearHistory(kind);
  }

  function open(h: HistoryItem) {
    onopen(h.kind === "correction" && h.result ? h.result : h.text);
  }
</script>

<div class="head">
  <h2>Histórico</h2>
  <div class="views" role="tablist" aria-label="Histórico">
    <button type="button" role="tab" aria-selected={view === "list"} class:active={view === "list"} onclick={() => (view = "list")}
      >Lista</button
    >
    <button type="button" role="tab" aria-selected={view === "stats"} class:active={view === "stats"} onclick={() => (view = "stats")}
      >Estatísticas</button
    >
    <button type="button" role="tab" aria-selected={view === "decks"} class:active={view === "decks"} onclick={() => (view = "decks")}
      >Baralhos</button
    >
  </div>
</div>

{#if disabled}
  <p class="note">
    O histórico está desligado; novas buscas, traduções e correções não são guardadas.
    {#if onsettings}<button type="button" class="link" onclick={onsettings}>Ligar nas configurações</button>{/if}
  </p>
{/if}

{#if view === "stats"}
  <StatsPage {onopen} ondecks={() => (view = "decks")} />
{:else if view === "decks"}
  <DecksPage onstats={() => (view = "stats")} />
{:else}
  <div class="tools">
    <div class="chips" role="group" aria-label="Tipo">
      {#each KINDS as k (k.label)}
        <button type="button" class:active={kind === k.kind} aria-pressed={kind === k.kind} onclick={() => (kind = k.kind)}
          >{k.label}</button
        >
      {/each}
    </div>
    <input bind:value={filter} placeholder="Filtrar" aria-label="Filtrar o histórico" spellcheck="false" />
    <button type="button" class="danger" class:confirming disabled={items.length === 0} onclick={clearAll}
      >{confirming ? "Clique de novo (apaga também das estatísticas)" : clearLabel}</button
    >
  </div>

  {#if empty}
    <p class="note">
      {#if kind === "correction"}
        Nenhum erro guardado ainda. Os erros apontados pelo corretor aparecem aqui.
      {:else}
        Nada aqui ainda. Tudo que você consultar ou traduzir pelo atalho ou pela busca aparece aqui.
      {/if}
    </p>
  {:else if loaded && items.length === 0}
    <p class="note">Nada no histórico com “{filter}”.</p>
  {/if}

  {#each groups as g (g.day)}
    <section class="card">
      <h3>{g.day}</h3>
      <ul>
        {#each g.items as h (h.id)}
          <li>
            <span class="time">{timeLabel(h.at)}</span>
            <span class="badge {h.kind}" title={historyKindLabel(h.kind)}>{historyKindLabel(h.kind)}</span>
            <button type="button" class="text" class:sentence={!h.is_word && h.kind !== "correction"} onclick={() => open(h)}>
              {#if h.kind === "correction"}
                <s>{h.text}</s>{#if h.result}<span class="arrow">&nbsp;→&nbsp;</span>{h.result}{/if}
              {:else}
                {h.text}{#if h.kind === "translation" && h.result}<span class="result">&nbsp;→ {h.result}</span>{/if}
              {/if}
            </button>
            {#if h.count > 1}<span class="count" title="Vezes no histórico">×{h.count}</span>{/if}
            <span class="origin">
              {h.kind === "correction" ? errorCategoryLabel(h.category) : originLabel(h.origin)}
            </span>
            {#if h.kind !== "correction"}<FavoriteButton text={h.text} />{/if}
            <button
              type="button"
              class="remove"
              title="Tirar do histórico"
              aria-label="Tirar do histórico"
              onclick={() => removeHistory(h.text, h.kind)}>✕</button
            >
          </li>
        {/each}
      </ul>
    </section>
  {/each}
{/if}

<style>
  .views,
  .chips {
    display: flex;
    gap: 0.25rem;
    flex-wrap: wrap;
  }
  .views button,
  .chips button {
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
  .views button.active,
  .chips button.active {
    opacity: 1;
    font-weight: 600;
    border-color: #2f6fde;
    background: color-mix(in srgb, #2f6fde 14%, transparent);
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    flex-wrap: wrap;
    margin-bottom: 1rem;
  }
  .tools .chips {
    flex: 1;
  }
  .badge {
    flex: none;
    font-size: 0.7rem;
    border-radius: 6px;
    padding: 0 0.4rem;
    background: color-mix(in srgb, currentColor 8%, transparent);
    opacity: 0.85;
  }
  .badge.translation {
    background: color-mix(in srgb, #2f6fde 16%, transparent);
  }
  .badge.correction {
    background: color-mix(in srgb, #ec4647 16%, transparent);
  }
  .result,
  .arrow {
    opacity: 0.6;
  }
  s {
    text-decoration-color: #ec4647;
  }
  .count {
    font-size: 0.75rem;
    opacity: 0.6;
    font-variant-numeric: tabular-nums;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin-bottom: 1rem;
  }
  h2 {
    margin: 0;
    font-size: 1.2rem;
    flex: 1;
  }
  .tools input {
    font: inherit;
    padding: 0.35rem 0.7rem;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    background: transparent;
    color: inherit;
    width: 12rem;
  }
  .danger {
    font: inherit;
    font-size: 0.9rem;
    padding: 0.35rem 0.8rem;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    background: none;
    color: inherit;
    cursor: pointer;
  }
  .danger.confirming {
    border-color: #c62828;
    color: #c62828;
  }
  .danger:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .card {
    background: color-mix(in srgb, currentColor 4%, transparent);
    border-radius: 12px;
    padding: 0.75rem 1rem;
    margin-bottom: 0.8rem;
  }
  h3 {
    margin: 0 0 0.3rem;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    opacity: 0.6;
  }
  h3::first-letter {
    text-transform: uppercase;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.15rem 0;
  }
  .time {
    font-size: 0.8rem;
    opacity: 0.55;
    font-variant-numeric: tabular-nums;
  }
  .text {
    flex: 1;
    min-width: 0;
    text-align: left;
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    padding: 0.1rem 0;
    cursor: pointer;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .text:hover {
    color: #2f6fde;
  }
  .text.sentence {
    font-style: italic;
  }
  .origin {
    font-size: 0.75rem;
    opacity: 0.5;
  }
  .remove {
    font: inherit;
    font-size: 0.8rem;
    color: inherit;
    background: none;
    border: none;
    border-radius: 6px;
    padding: 0.2rem 0.35rem;
    opacity: 0.45;
    cursor: pointer;
  }
  .remove:hover {
    opacity: 1;
    background: color-mix(in srgb, currentColor 10%, transparent);
  }
  .note {
    opacity: 0.7;
    font-size: 0.92rem;
  }
  .link {
    font: inherit;
    color: #2f6fde;
    background: none;
    border: none;
    padding: 0;
    cursor: pointer;
  }
</style>
