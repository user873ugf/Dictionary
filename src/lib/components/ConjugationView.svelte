<script lang="ts">
  // Conjugação de um verbo dentro do verbete: fechada até o usuário abrir,
  // e só então busca as formas no pacote.
  import { conjugate, type Language } from "../api";
  import { conjugationView, type ConjugationView } from "../conjugation";

  interface Props {
    language: Language;
    lemma: string;
    /** Popup: tabelas mais estreitas. */
    compact?: boolean;
  }

  let { language, lemma, compact = false }: Props = $props();

  let open = $state(false);
  let loaded = $state<string | null>(null);
  let view = $state<ConjugationView | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);

  $effect(() => {
    const key = `${language}:${lemma}`;
    if (!open || loaded === key) return;
    loading = true;
    error = null;
    conjugate(language, lemma)
      .then((c) => {
        view = conjugationView(c);
        loaded = key;
      })
      .catch((e) => (error = String(e)))
      .finally(() => (loading = false));
  });
</script>

<details class="conjugation" bind:open>
  <summary>Conjugação</summary>
  {#if loading && !view}
    <p class="note">Carregando…</p>
  {:else if error}
    <p class="error">{error}</p>
  {:else if loaded && !view}
    <p class="note">O dicionário não traz a conjugação de “{lemma}”.</p>
  {:else if view}
    <p class="summary">
      {#each view.summary as s, i (s.label)}
        {#if i > 0}<span class="sep">·</span>{/if}
        <span class="label">{s.label}:</span> <strong>{s.value}</strong>
      {/each}
    </p>
    {#each view.moods as mood, m (m)}
      {#if mood.title}<h4>{mood.title}</h4>{/if}
      <div class="grid" class:compact>
        {#each mood.tenses as t (t.title)}
          <table>
            <caption>
              {t.title}
              {#if t.note}<span class="en">{t.note}</span>{/if}
            </caption>
            <tbody>
              {#each t.rows as r, i (i)}
                <tr>
                  <th scope="row">{r.person}</th>
                  <td>{r.form || "—"}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/each}
      </div>
    {/each}
    {#if view.incomplete}
      <p class="note">
        Algumas formas podem faltar: o pacote foi gerado antes da conjugação completa. Para
        atualizar, rode <code>cargo run -p builder --release -- upgrade {language}</code>.
      </p>
    {/if}
  {/if}
</details>

<style>
  .conjugation {
    margin: 0.5rem 0 0;
    font-size: 0.9rem;
  }
  summary {
    cursor: pointer;
    color: #2f6fde;
    width: fit-content;
  }
  .summary {
    margin: 0.4rem 0;
    line-height: 1.6;
  }
  .label {
    opacity: 0.65;
  }
  .sep {
    margin: 0 0.4rem;
    opacity: 0.4;
  }
  h4 {
    margin: 0.7rem 0 0.3rem;
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    opacity: 0.6;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(11.5rem, 1fr));
    gap: 0.5rem 0.9rem;
  }
  .grid.compact {
    grid-template-columns: repeat(auto-fill, minmax(9.5rem, 1fr));
  }
  table {
    border-collapse: collapse;
    width: 100%;
    user-select: text;
  }
  caption {
    text-align: left;
    font-weight: 600;
    padding-bottom: 0.15rem;
  }
  .en {
    display: block;
    font-weight: 400;
    font-size: 0.8em;
    opacity: 0.55;
  }
  th {
    font-weight: 400;
    text-align: left;
    opacity: 0.6;
    padding: 0.05rem 0.5rem 0.05rem 0;
    white-space: nowrap;
    width: 1%;
  }
  td {
    padding: 0.05rem 0;
  }
  .note {
    opacity: 0.7;
    font-size: 0.85rem;
  }
  .error {
    color: #c62828;
  }
  code {
    font-size: 0.85em;
    overflow-wrap: anywhere;
  }
</style>
