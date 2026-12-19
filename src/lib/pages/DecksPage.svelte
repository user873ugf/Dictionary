<script lang="ts">
  // Baralhos de flashcards guardados no app (aba Baralhos do Histórico):
  // ver e editar os cartões, renomear, apagar e salvar como CSV.
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy, onMount } from "svelte";
  import {
    deckCards,
    deckDelete,
    deckRemoveCard,
    deckRename,
    deckSaveCsv,
    decksList,
    deckUpdateCard,
    isTauri,
    type DeckSummary,
    type SavedCard,
  } from "../api";
  import { posLabel } from "../format";
  import { fileName, sourceLabel } from "../flashcards";

  interface Props {
    /** Vai para as Estatísticas, onde fica o botão Exportar. */
    onstats?: () => void;
  }

  let { onstats }: Props = $props();

  let decks = $state<DeckSummary[]>([]);
  let openId = $state<number | null>(null);
  let cards = $state<SavedCard[]>([]);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  let ankiHeader = $state(true);
  let renaming = $state<string | null>(null);
  let confirmDelete = $state(false);
  let editing = $state<number | null>(null);
  let draft = $state({ front: "", back: "", example: "" });

  const deck = $derived(decks.find((d) => d.id === openId) ?? null);

  async function refresh() {
    try {
      decks = await decksList();
      if (openId !== null && !decks.some((d) => d.id === openId)) openId = null;
      cards = openId === null ? [] : await deckCards(openId);
      error = null;
    } catch (e) {
      error = String(e);
    }
  }

  let unlisten: (() => void) | null = null;
  onMount(() => {
    void refresh();
    if (isTauri()) void listen("decks-changed", () => void refresh()).then((u) => (unlisten = u));
  });
  onDestroy(() => unlisten?.());

  async function open(id: number) {
    openId = openId === id ? null : id;
    renaming = null;
    confirmDelete = false;
    editing = null;
    message = null;
    await refresh();
  }

  async function run(f: () => Promise<unknown>) {
    error = null;
    try {
      await f();
    } catch (e) {
      error = String(e);
    }
    await refresh();
  }

  function saveCsv(id: number) {
    return run(async () => {
      const path = await deckSaveCsv(id, { anki_header: ankiHeader, deck: null });
      message = `Salvo em Downloads: ${fileName(path)}. No Anki: Arquivo › Importar.`;
    });
  }

  function rename(id: number) {
    const name = renaming ?? "";
    return run(async () => {
      await deckRename(id, name);
      renaming = null;
    });
  }

  function remove(id: number) {
    if (!confirmDelete) {
      confirmDelete = true;
      return;
    }
    confirmDelete = false;
    return run(() => deckDelete(id));
  }

  function startEdit(c: SavedCard) {
    editing = c.id;
    draft = { front: c.front, back: c.back, example: c.example ?? "" };
  }

  function saveEdit(c: SavedCard) {
    return run(async () => {
      const ok = await deckUpdateCard(c.id, {
        ...c,
        front: draft.front,
        back: draft.back,
        example: draft.example.trim() || null,
      });
      if (!ok) throw new Error("Já existe outro cartão com essa frente neste baralho.");
      editing = null;
    });
  }
</script>

{#if error}
  <p class="error">{error}</p>
{/if}

{#if decks.length === 0}
  <p class="note">
    Nenhum baralho ainda. Em
    {#if onstats}<button type="button" class="link" onclick={onstats}>Estatísticas</button>{:else}Estatísticas{/if}, use
    <strong>Exportar</strong> para montar os cartões e guardá-los aqui.
  </p>
{:else}
  <ul class="decks">
    {#each decks as d (d.id)}
      <li class:open={openId === d.id}>
        <button type="button" class="deck" aria-expanded={openId === d.id} onclick={() => open(d.id)}>
          <span class="name">{d.name}</span>
          <span class="sub">{d.cards} {d.cards === 1 ? "cartão" : "cartões"} · {new Date(d.updated).toLocaleDateString("pt-BR")}</span>
        </button>
      </li>
    {/each}
  </ul>
{/if}

{#if deck}
  <section class="card" aria-label="Baralho {deck.name}">
    <div class="tools">
      {#if renaming !== null}
        <input bind:value={renaming} aria-label="Novo nome" spellcheck="false" />
        <button type="button" onclick={() => rename(deck.id)}>Salvar nome</button>
        <button type="button" onclick={() => (renaming = null)}>Cancelar</button>
      {:else}
        <h3>{deck.name}</h3>
        <button type="button" onclick={() => (renaming = deck.name)}>Renomear</button>
      {/if}
      <span class="spacer"></span>
      <label class="check" title="Cabeçalhos #separator, #deck, #columns e #tags column do Anki 2.1.54+. Desligue para outros apps.">
        <input type="checkbox" bind:checked={ankiHeader} /> Formato do Anki
      </label>
      <button type="button" class="primary" disabled={deck.cards === 0} onclick={() => saveCsv(deck.id)}>Salvar CSV</button>
      <button type="button" class="danger" onclick={() => remove(deck.id)}
        >{confirmDelete ? "Clique de novo para apagar" : "Apagar baralho"}</button
      >
    </div>
    {#if message}<p class="ok">{message}</p>{/if}

    {#if cards.length === 0}
      <p class="note">Baralho vazio.</p>
    {:else}
      <ol class="cards">
        {#each cards as c (c.id)}
          <li>
            {#if editing === c.id}
              <div class="edit">
                <input bind:value={draft.front} aria-label="Frente" />
                <textarea bind:value={draft.back} rows="3" aria-label="Verso"></textarea>
                <input bind:value={draft.example} aria-label="Exemplo" placeholder="Exemplo (opcional)" />
                <div>
                  <button type="button" class="primary" onclick={() => saveEdit(c)}>Salvar</button>
                  <button type="button" onclick={() => (editing = null)}>Cancelar</button>
                </div>
              </div>
            {:else}
              <div class="face">
                <strong>{c.front}</strong>
                {#if c.pos}<span class="sub">{posLabel(c.pos)}</span>{/if}
                <span class="sub">{sourceLabel(c.source)}</span>
              </div>
              <div class="back">{c.back}</div>
              {#if c.example}<div class="ex">{c.example}</div>{/if}
              <div class="actions">
                <button type="button" class="link" onclick={() => startEdit(c)}>Editar</button>
                <button type="button" class="link" onclick={() => run(() => deckRemoveCard(c.id))}>Tirar</button>
              </div>
            {/if}
          </li>
        {/each}
      </ol>
    {/if}
  </section>
{/if}

<style>
  .decks {
    list-style: none;
    margin: 0 0 1rem;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(14rem, 1fr));
    gap: 0.5rem;
  }
  .deck {
    width: 100%;
    font: inherit;
    color: inherit;
    text-align: left;
    background: color-mix(in srgb, currentColor 4%, transparent);
    border: 1px solid transparent;
    border-radius: 12px;
    padding: 0.6rem 0.9rem;
    cursor: pointer;
    display: flex;
    flex-direction: column;
  }
  li.open .deck {
    border-color: #2f6fde;
  }
  .name {
    font-weight: 600;
  }
  .sub {
    font-size: 0.8rem;
    opacity: 0.65;
    margin-left: 0.3rem;
  }
  .deck .sub {
    margin-left: 0;
  }
  .card {
    background: color-mix(in srgb, currentColor 4%, transparent);
    border-radius: 12px;
    padding: 0.75rem 1rem;
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    margin-bottom: 0.6rem;
  }
  .spacer {
    flex: 1;
  }
  h3 {
    margin: 0;
    font-size: 1rem;
  }
  .check {
    display: inline-flex;
    gap: 0.3rem;
    align-items: center;
    font-size: 0.88rem;
  }
  .cards {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .cards li {
    padding: 0.45rem 0;
    border-top: 1px solid color-mix(in srgb, currentColor 8%, transparent);
  }
  .back {
    white-space: pre-line;
    font-size: 0.92rem;
  }
  .ex {
    font-style: italic;
    opacity: 0.75;
    font-size: 0.88rem;
  }
  .actions {
    display: flex;
    gap: 0.8rem;
    margin-top: 0.15rem;
  }
  .edit {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  input,
  textarea {
    font: inherit;
    color: inherit;
    background: color-mix(in srgb, currentColor 6%, transparent);
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 6px;
    padding: 0.2rem 0.4rem;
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
  button.danger {
    color: #c62828;
  }
  button.link {
    background: none;
    border: none;
    color: #2f6fde;
    padding: 0;
    font-size: 0.85rem;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .note {
    opacity: 0.75;
  }
  .error {
    color: #c62828;
  }
  .ok {
    color: #008a17;
    font-size: 0.9rem;
  }
</style>
