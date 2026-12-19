<script lang="ts">
  // Exportação para flashcards, aberta pelo botão "Exportar" das
  // Estatísticas: escolhe as fontes e a frequência (o período vem da
  // página), mostra a prévia dos cartões e salva como CSV (pronto para o
  // Anki) ou como baralho dentro do app.
  import {
    deckAddCards,
    deckCreate,
    decksList,
    flashcardsPreview,
    flashcardsSaveCsv,
    type Card,
    type CardSet,
    type CardSource,
    type DeckSummary,
  } from "../api";
  import { posLabel } from "../format";
  import { defaultDeckName, fileName, pickCards, SOURCES, sourceLabel, summary } from "../flashcards";

  interface Props {
    /** Início do período escolhido nas Estatísticas (ms); `null` = tudo. */
    since: number | null;
    periodLabel: string;
    onclose: () => void;
    /** Abre a aba Baralhos. */
    ondecks?: () => void;
  }

  let { since, periodLabel, onclose, ondecks }: Props = $props();

  let sources = $state<Set<CardSource>>(new Set(["lookups", "translations", "favorites", "errors"]));
  let minCount = $state(1);
  let limit = $state(200);

  let set = $state<CardSet | null>(null);
  let excluded = $state<Set<number>>(new Set());
  let loading = $state(false);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);

  let deckName = $state(defaultDeckName());
  let ankiHeader = $state(true);
  let decks = $state<DeckSummary[]>([]);
  let target = $state<number | "new">("new");
  let busy = $state(false);

  const chosen = $derived(set ? pickCards(set.cards, excluded) : []);

  function toggleSource(s: CardSource) {
    const next = new Set(sources);
    if (next.has(s)) next.delete(s);
    else next.add(s);
    sources = next;
  }

  function toggleCard(i: number) {
    const next = new Set(excluded);
    if (next.has(i)) next.delete(i);
    else next.add(i);
    excluded = next;
  }

  async function preview() {
    loading = true;
    error = null;
    message = null;
    try {
      set = await flashcardsPreview({
        sources: SOURCES.map((s) => s.source).filter((s) => sources.has(s)),
        since,
        until: null,
        min_count: Math.max(1, Math.floor(minCount) || 1),
        limit: Math.min(5000, Math.max(1, Math.floor(limit) || 200)),
      });
      excluded = new Set();
      decks = await decksList().catch(() => []);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function saveCsv() {
    busy = true;
    error = null;
    try {
      const path = await flashcardsSaveCsv(deckName, chosen, {
        anki_header: ankiHeader,
        deck: ankiHeader ? deckName.trim() || null : null,
      });
      message = `Salvo em Downloads: ${fileName(path)}. No Anki: Arquivo › Importar.`;
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function saveDeck() {
    busy = true;
    error = null;
    try {
      if (target === "new") {
        const deck = await deckCreate(deckName, chosen);
        message = `Baralho "${deck.name}" criado com ${deck.cards} ${deck.cards === 1 ? "cartão" : "cartões"}.`;
      } else {
        const n = await deckAddCards(target, chosen);
        const name = decks.find((d) => d.id === target)?.name ?? "";
        const rep = chosen.length - n;
        message = `${n} ${n === 1 ? "cartão entrou" : "cartões entraram"} em "${name}"${rep > 0 ? ` (${rep} já ${rep === 1 ? "estava" : "estavam"} lá)` : ""}.`;
      }
      decks = await decksList().catch(() => decks);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function back(c: Card): string {
    return c.back.replace(/\n/g, " · ");
  }
</script>

<section class="panel" aria-label="Exportar para flashcards">
  <div class="title">
    <h3>Exportar para flashcards</h3>
    <button type="button" class="close" aria-label="Fechar" onclick={onclose}>×</button>
  </div>

  <div class="row">
    {#each SOURCES as s (s.source)}
      <label class="check">
        <input type="checkbox" checked={sources.has(s.source)} onchange={() => toggleSource(s.source)} />
        {s.label}
      </label>
    {/each}
  </div>
  <div class="row">
    <span class="muted">Período: <strong>{periodLabel}</strong> (o mesmo das Estatísticas)</span>
    <label>
      Vistos pelo menos
      <input type="number" min="1" max="999" bind:value={minCount} class="num" />
      {minCount === 1 ? "vez" : "vezes"}
    </label>
    <label>
      Até
      <input type="number" min="1" max="5000" bind:value={limit} class="num" />
      cartões
    </label>
    <button type="button" class="primary" disabled={loading || sources.size === 0} onclick={preview}
      >{loading ? "Montando…" : set ? "Atualizar prévia" : "Gerar prévia"}</button
    >
  </div>
  {#if loading}
    <p class="muted">Consultando o dicionário para montar o verso…</p>
  {/if}

  {#if error}
    <p class="error">{error}</p>
  {/if}

  {#if set}
    <p class="muted">
      {summary(set.cards.length, set.skipped)}{#if excluded.size > 0}; {chosen.length} marcados{/if}.
    </p>
    {#if set.cards.length === 0}
      <p class="muted">Nada para exportar com esses filtros. Tente outro período ou outras fontes.</p>
    {:else}
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th></th>
              <th>Frente</th>
              <th>Verso</th>
              <th>Exemplo</th>
              <th>Classe</th>
              <th>Fonte</th>
            </tr>
          </thead>
          <tbody>
            {#each set.cards as c, i (i)}
              <tr class:off={excluded.has(i)}>
                <td>
                  <input
                    type="checkbox"
                    aria-label="Incluir {c.front}"
                    checked={!excluded.has(i)}
                    onchange={() => toggleCard(i)}
                  />
                </td>
                <td class="front">{c.front}</td>
                <td title={c.back}>{back(c)}</td>
                <td class="ex" title={c.example ?? ""}>{c.example ?? ""}</td>
                <td>{c.pos ? posLabel(c.pos) : ""}</td>
                <td class="muted">{sourceLabel(c.source)}{c.count > 1 ? ` ×${c.count}` : ""}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>

      <div class="row out">
        <label>
          Nome do baralho
          <input bind:value={deckName} class="name" spellcheck="false" />
        </label>
        <label class="check" title="Começa o arquivo com #separator, #deck, #columns e #tags column, que o Anki 2.1.54+ lê sozinho. Desligue para outros apps.">
          <input type="checkbox" bind:checked={ankiHeader} />
          Formato do Anki
        </label>
        <button type="button" class="primary" disabled={busy || chosen.length === 0} onclick={saveCsv}>Salvar CSV</button>
      </div>
      <div class="row out">
        <label>
          Guardar no app em
          <select bind:value={target}>
            <option value="new">novo baralho "{deckName.trim() || "sem nome"}"</option>
            {#each decks as d (d.id)}
              <option value={d.id}>{d.name} ({d.cards})</option>
            {/each}
          </select>
        </label>
        <button type="button" disabled={busy || chosen.length === 0} onclick={saveDeck}>Guardar baralho</button>
        {#if ondecks}<button type="button" class="link" onclick={ondecks}>Ver baralhos</button>{/if}
      </div>
    {/if}
  {/if}

  {#if message}
    <p class="ok">{message}</p>
  {/if}
</section>

<style>
  .panel {
    background: color-mix(in srgb, #2f6fde 6%, transparent);
    border: 1px solid color-mix(in srgb, #2f6fde 30%, transparent);
    border-radius: 12px;
    padding: 0.75rem 1rem;
    margin-bottom: 1rem;
  }
  .title {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  h3 {
    margin: 0 0 0.5rem;
    font-size: 0.95rem;
  }
  .close {
    font: inherit;
    font-size: 1.2rem;
    line-height: 1;
    background: none;
    border: none;
    color: inherit;
    cursor: pointer;
    opacity: 0.6;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
    margin: 0.4rem 0;
    font-size: 0.9rem;
  }
  .row.out {
    margin-top: 0.6rem;
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
  }
  input.num {
    width: 4.2rem;
  }
  input.name {
    width: 14rem;
  }
  input,
  select {
    font: inherit;
    color: inherit;
    background: color-mix(in srgb, currentColor 6%, transparent);
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 6px;
    padding: 0.15rem 0.4rem;
  }
  select option {
    color: initial;
  }
  button {
    font: inherit;
    font-size: 0.88rem;
    color: inherit;
    background: color-mix(in srgb, currentColor 6%, transparent);
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 8px;
    padding: 0.25rem 0.8rem;
    cursor: pointer;
  }
  button.primary {
    background: #2f6fde;
    border-color: #2f6fde;
    color: white;
  }
  button.link {
    background: none;
    border: none;
    color: #2f6fde;
    padding: 0;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .table-wrap {
    max-height: 22rem;
    overflow: auto;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, currentColor 12%, transparent);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.86rem;
  }
  th {
    position: sticky;
    top: 0;
    text-align: left;
    font-weight: 600;
    background: Canvas;
    padding: 0.3rem 0.4rem;
  }
  td {
    padding: 0.2rem 0.4rem;
    border-top: 1px solid color-mix(in srgb, currentColor 8%, transparent);
    max-width: 18rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  td.front {
    font-weight: 600;
  }
  td.ex {
    font-style: italic;
    opacity: 0.8;
  }
  tr.off td:not(:first-child) {
    opacity: 0.4;
    text-decoration: line-through;
  }
  .muted {
    opacity: 0.7;
    font-size: 0.88rem;
  }
  .error {
    color: #c62828;
  }
  .ok {
    color: #008a17;
    font-size: 0.9rem;
  }
</style>
