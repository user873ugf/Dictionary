<script lang="ts">
  // Histórico de erros do corretor, na aba Corrigir: o trecho errado, a
  // correção aceita, o tipo e quantas vezes o erro apareceu. Vem do histórico
  // unificado (tipo "correction"), o mesmo que alimenta as Estatísticas.
  import { listen } from "@tauri-apps/api/event";
  import { clearHistory, getHistory, isTauri, type HistoryItem } from "../api";
  import { dayLabel, timeLabel } from "../format";
  import { categoryInfo, CATEGORIES, type Category } from "../grammar";

  interface Props {
    onword?: (word: string) => void;
  }

  let { onword }: Props = $props();

  let items = $state<HistoryItem[]>([]);
  let filter = $state<Category | "all">("all");
  let limit = $state(20);
  let confirming = $state(false);

  async function refresh() {
    items = await getHistory("correction").catch(() => []);
  }

  $effect(() => {
    if (!isTauri()) return;
    void refresh();
    const un = listen("library-changed", () => void refresh());
    return () => void un.then((f) => f());
  });

  function categoryOf(item: HistoryItem): Category {
    const c = item.category as Category | null;
    return c && CATEGORIES.some((x) => x.id === c) ? c : "other";
  }

  const shown = $derived(
    filter === "all" ? items : items.filter((i) => categoryOf(i) === filter),
  );

  async function clearAll() {
    if (!confirming) {
      confirming = true;
      setTimeout(() => (confirming = false), 4000);
      return;
    }
    confirming = false;
    await clearHistory("correction");
  }

  function lookupable(text: string): boolean {
    return /\p{L}/u.test(text) && text.trim().split(/\s+/).length <= 3;
  }

  function when(at: number): string {
    const day = dayLabel(at);
    return day === "Hoje" ? timeLabel(at) : `${day}, ${timeLabel(at)}`;
  }
</script>

<details class="card" open={items.length > 0}>
  <summary>Histórico de erros <span class="n">{items.length}</span></summary>
  {#if items.length === 0}
    <p class="note">
      Os erros encontrados nas verificações (aqui e pelo atalho) aparecem aqui, com a correção que
      você aceitou. Eles também entram nas Estatísticas.
    </p>
  {:else}
    <div class="bar">
      <select bind:value={filter} aria-label="Tipo de erro">
        <option value="all">Todos os tipos</option>
        {#each CATEGORIES as c (c.id)}
          <option value={c.id}>{c.label}</option>
        {/each}
      </select>
      <button type="button" class="danger" class:confirming onclick={clearAll}
        >{confirming ? "Clique de novo para apagar" : "Limpar"}</button
      >
    </div>
    <ul>
      {#each shown.slice(0, limit) as item (item.id)}
        {@const cat = categoryInfo(categoryOf(item))}
        <li style:--c={cat.color}>
          <span class="cat" title={cat.hint}>{cat.label}</span>
          <span class="fix">
            {#if onword && lookupable(item.text)}
              <button type="button" class="word" title="Ver no dicionário" onclick={() => onword(item.text)}
                >{item.text}</button
              >
            {:else}
              <span class="error">{item.text}</span>
            {/if}
            {#if item.result !== null}
              <span class="arrow" aria-hidden="true">→</span>
              <span class="result">{item.result || "(apagado)"}</span>
            {/if}
          </span>
          <span class="meta">
            {#if item.count > 1}<strong>{item.count}×</strong> ·{/if}
            {item.lang ?? ""} · {when(item.at)}
          </span>
        </li>
      {/each}
    </ul>
    {#if shown.length > limit}
      <button type="button" class="more" onclick={() => (limit += 50)}>Mostrar mais</button>
    {/if}
  {/if}
</details>

<style>
  .card {
    border: 1px solid color-mix(in srgb, currentColor 12%, transparent);
    border-radius: 10px;
    padding: 0.8rem 1rem;
    margin-top: 1rem;
  }
  summary {
    cursor: pointer;
    font-weight: 600;
  }
  .n {
    font-weight: 400;
    opacity: 0.6;
    font-size: 0.85rem;
  }
  .note {
    opacity: 0.7;
    font-size: 0.9rem;
  }
  .bar {
    display: flex;
    justify-content: space-between;
    margin: 0.6rem 0;
  }
  select,
  button {
    font: inherit;
    font-size: 0.85rem;
    color: inherit;
    background: transparent;
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 6px;
    padding: 0.2rem 0.6rem;
    cursor: pointer;
  }
  select option {
    color: initial;
  }
  button.danger.confirming {
    color: #fff;
    background: #c62828;
    border-color: #c62828;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: grid;
    grid-template-columns: 6.5rem 1fr auto;
    align-items: baseline;
    gap: 0.6rem;
    padding: 0.35rem 0;
    border-bottom: 1px solid color-mix(in srgb, currentColor 7%, transparent);
  }
  .cat {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--c);
  }
  .fix {
    overflow-wrap: anywhere;
  }
  .error,
  .word {
    text-decoration: line-through;
    text-decoration-color: var(--c);
  }
  .word {
    border: none;
    padding: 0;
    font-size: inherit;
  }
  .word:hover {
    text-decoration: underline;
  }
  .arrow {
    opacity: 0.5;
    margin: 0 0.25rem;
  }
  .result {
    font-weight: 600;
  }
  .meta {
    font-size: 0.75rem;
    opacity: 0.6;
    white-space: nowrap;
  }
  .more {
    margin-top: 0.5rem;
  }
</style>
