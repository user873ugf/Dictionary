<script lang="ts">
  // Favoritos: palavras e frases marcadas com ☆ no popup ou na busca.
  import type { Favorite } from "../api";
  import FavoriteButton from "../components/FavoriteButton.svelte";
  import { dayLabel, libraryKey } from "../format";
  import { library } from "../library.svelte";

  interface Props {
    onopen: (text: string) => void;
  }

  let { onopen }: Props = $props();

  let filter = $state("");
  let order = $state<"recent" | "alpha">("recent");
  let copied = $state(false);

  const items = $derived.by((): Favorite[] => {
    const k = libraryKey(filter);
    const list = k
      ? library.favorites.filter((f) => libraryKey(f.text).includes(k))
      : [...library.favorites];
    if (order === "alpha") list.sort((a, b) => a.text.localeCompare(b.text, "pt-BR"));
    return list;
  });

  async function copyAll() {
    await navigator.clipboard.writeText(items.map((f) => f.text).join("\n"));
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
</script>

<div class="head">
  <h2>Favoritos</h2>
  <input bind:value={filter} placeholder="Filtrar" aria-label="Filtrar os favoritos" spellcheck="false" />
  <select bind:value={order} aria-label="Ordem">
    <option value="recent">Mais recentes</option>
    <option value="alpha">De A a Z</option>
  </select>
  <button type="button" class="secondary" disabled={items.length === 0} onclick={copyAll}>
    {copied ? "Copiado" : "Copiar lista"}
  </button>
</div>

{#if library.favorites.length === 0}
  <p class="note">
    Nenhum favorito ainda. Clique na ☆ ao lado de uma palavra no popup ou na busca (ou aperte
    Ctrl+D no popup) para guardá-la aqui.
  </p>
{:else if items.length === 0}
  <p class="note">Nenhum favorito com “{filter}”.</p>
{:else}
  <section class="card">
    <ul>
      {#each items as f (libraryKey(f.text))}
        <li>
          <FavoriteButton text={f.text} />
          <button type="button" class="text" class:sentence={f.kind === "sentence"} onclick={() => onopen(f.text)}>
            {f.text}
          </button>
          <span class="added">{dayLabel(f.added)}</span>
        </li>
      {/each}
    </ul>
  </section>
  <p class="note small">{library.favorites.length} favoritos</p>
{/if}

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
  input,
  select,
  .secondary {
    font: inherit;
    font-size: 0.92rem;
    padding: 0.35rem 0.7rem;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    background: transparent;
    color: inherit;
  }
  input {
    width: 12rem;
  }
  select option {
    background: var(--surface);
  }
  .secondary {
    cursor: pointer;
  }
  .secondary:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .card {
    background: color-mix(in srgb, currentColor 4%, transparent);
    border-radius: 12px;
    padding: 0.6rem 1rem;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.1rem 0;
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
  .added {
    font-size: 0.78rem;
    opacity: 0.5;
    white-space: nowrap;
  }
  .note {
    opacity: 0.7;
    font-size: 0.92rem;
  }
  .small {
    font-size: 0.8rem;
    text-align: right;
  }
</style>
