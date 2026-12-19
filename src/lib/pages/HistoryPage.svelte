<script lang="ts">
  // Histórico: consultas feitas pelo popup e pela busca, agrupadas por dia.
  import { clearHistory, removeHistory } from "../api";
  import FavoriteButton from "../components/FavoriteButton.svelte";
  import { groupByDay, libraryKey, timeLabel } from "../format";
  import { library } from "../library.svelte";

  interface Props {
    onopen: (text: string) => void;
    /** Histórico desligado nas configurações. */
    disabled?: boolean;
    onsettings?: () => void;
  }

  let { onopen, disabled = false, onsettings }: Props = $props();

  let filter = $state("");
  let confirming = $state(false);

  const items = $derived.by(() => {
    const k = libraryKey(filter);
    return k ? library.history.filter((h) => libraryKey(h.text).includes(k)) : library.history;
  });
  const groups = $derived(groupByDay(items, (h) => h.at));

  async function clearAll() {
    if (!confirming) {
      confirming = true;
      setTimeout(() => (confirming = false), 4000);
      return;
    }
    confirming = false;
    await clearHistory();
  }
</script>

<div class="head">
  <h2>Histórico</h2>
  <input bind:value={filter} placeholder="Filtrar" aria-label="Filtrar o histórico" spellcheck="false" />
  <button
    type="button"
    class="danger"
    class:confirming
    disabled={library.history.length === 0}
    onclick={clearAll}>{confirming ? "Clique de novo para apagar tudo" : "Limpar histórico"}</button
  >
</div>

{#if disabled}
  <p class="note">
    O histórico está desligado; novas consultas não são guardadas.
    {#if onsettings}<button type="button" class="link" onclick={onsettings}>Ligar nas configurações</button>{/if}
  </p>
{/if}

{#if library.history.length === 0}
  <p class="note">
    Nenhuma consulta ainda. Tudo que você consultar pelo atalho ou pela busca aparece aqui.
  </p>
{:else if items.length === 0}
  <p class="note">Nada no histórico com “{filter}”.</p>
{/if}

{#each groups as g (g.day)}
  <section class="card">
    <h3>{g.day}</h3>
    <ul>
      {#each g.items as h (libraryKey(h.text))}
        <li>
          <span class="time">{timeLabel(h.at)}</span>
          <button type="button" class="text" class:sentence={h.kind === "sentence"} onclick={() => onopen(h.text)}>
            {h.text}
          </button>
          <span class="origin" title={h.origin === "popup" ? "Pelo atalho" : "Pela busca"}>
            {h.origin === "popup" ? "atalho" : "busca"}
          </span>
          <FavoriteButton text={h.text} />
          <button
            type="button"
            class="remove"
            title="Tirar do histórico"
            aria-label="Tirar do histórico"
            onclick={() => removeHistory(h.text)}>✕</button
          >
        </li>
      {/each}
    </ul>
  </section>
{/each}

<style>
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
  .head input {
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
