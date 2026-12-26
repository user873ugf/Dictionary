<script lang="ts">
  // Balão do corretor no PC inteiro: explica o erro em que o usuário clicou.
  // Não corrige nada no app; dá a correção para copiar, o link para o verbete
  // e as ações do dicionário pessoal.
  import { tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { openSearch } from "./lib/api";
  import { monitorRecheck } from "./lib/monitor";
  import {
    categoryInfo,
    grammarSetRule,
    grammarSetWord,
    languageLabel,
    type GrammarIssue,
  } from "./lib/grammar";

  interface Payload {
    issues: GrammarIssue[];
    index: number;
  }

  let issues = $state<GrammarIssue[]>([]);
  let index = $state(0);
  let copied = $state<string | null>(null);
  const issue = $derived<GrammarIssue | null>(issues[index] ?? null);

  function show(p: Payload) {
    issues = p.issues;
    index = Math.min(p.index, Math.max(0, p.issues.length - 1));
    copied = null;
  }

  void listen<Payload>("balloon-issue", (e) => show(e.payload));
  // A janela pode abrir depois do primeiro aviso: pede o erro atual.
  void invoke<Payload | null>("balloon_issue").then((b) => {
    if (b && issues.length === 0) show(b);
  });

  function step(delta: number) {
    if (issues.length === 0) return;
    index = (index + delta + issues.length) % issues.length;
    copied = null;
  }

  const cat = $derived(issue ? categoryInfo(issue.category) : null);
  /** Palavra a abrir no dicionário: a sugestão, numa palavra só; senão o trecho. */
  const lookupWord = $derived.by(() => {
    if (!issue) return "";
    const fix = issue.replacements[0];
    if (issue.category === "spelling" && fix && !fix.includes(" ")) return fix;
    return issue.error.trim();
  });

  // O balão abre com a altura do conteúdo, sem precisar rolar.
  let article = $state<HTMLElement | null>(null);
  $effect(() => {
    void issue;
    void copied;
    void tick().then(() => {
      // A altura do texto mais a borda colorida de cima.
      if (article)
        void invoke("balloon_fit", {
          height: article.scrollHeight + article.offsetHeight - article.clientHeight,
        });
    });
  });

  function close() {
    void invoke("balloon_hide");
  }

  async function copy(text: string) {
    await navigator.clipboard.writeText(text);
    copied = text;
  }

  async function addWord() {
    if (!issue) return;
    await grammarSetWord(issue.error, true);
    await monitorRecheck();
  }

  async function disableRule() {
    if (!issue) return;
    await grammarSetRule(issue.rule_id, issue.rule || issue.message, true);
    await monitorRecheck();
  }

  function lookup() {
    if (lookupWord) void openSearch(lookupWord);
    close();
  }
</script>

{#if issue && cat}
  <article bind:this={article} style:--c={cat.color}>
    <header>
      <span class="tag">{cat.label}</span>
      <span class="lang">{languageLabel(issue.language)}</span>
      {#if issues.length > 1}
        <span class="nav">
          <button type="button" aria-label="Erro anterior" onclick={() => step(-1)}>‹</button>
          {index + 1} de {issues.length}
          <button type="button" aria-label="Próximo erro" onclick={() => step(1)}>›</button>
        </span>
      {/if}
      <button type="button" class="x" aria-label="Fechar" onclick={close}>✕</button>
    </header>
    <p class="title">{issue.short_message || cat.hint}</p>
    <p class="msg">{issue.message}</p>
    <p class="err"><span class="wrong">{issue.error}</span></p>
    {#if issue.replacements.length > 0}
      <div class="fixes">
        {#each issue.replacements.slice(0, 4) as r (r)}
          <button type="button" class="fix" title="Copiar a correção" onclick={() => copy(r)}>
            {r}{copied === r ? " ✓" : ""}
          </button>
        {/each}
      </div>
      <p class="hint">Clique numa correção para copiá-la. O texto no app não é alterado.</p>
    {/if}
    {#if issue.rule}
      <p class="rule">Regra: {issue.rule}</p>
    {/if}
    <footer>
      {#if lookupWord}
        <button type="button" class="link" onclick={lookup}>Ver “{lookupWord}” no dicionário</button>
      {/if}
      {#if issue.category === "spelling"}
        <button type="button" class="link" onclick={addWord}>Adicionar ao dicionário pessoal</button>
      {:else}
        <button type="button" class="link" onclick={disableRule}>Desligar esta regra</button>
      {/if}
    </footer>
  </article>
{/if}

<style>
  article {
    max-height: 100vh;
    overflow: auto;
    padding: 0.7rem 0.9rem;
    border-top: 4px solid var(--c);
    font-size: 0.92rem;
  }
  header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .tag {
    font-weight: 600;
    color: var(--c);
  }
  .lang {
    font-size: 0.8rem;
    opacity: 0.7;
    flex: 1;
  }
  .nav {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.8rem;
    opacity: 0.85;
  }
  .nav button {
    background: none;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    border-radius: 4px;
    color: inherit;
    cursor: pointer;
    font: inherit;
    padding: 0 0.4rem;
  }
  .x {
    background: none;
    border: none;
    color: inherit;
    cursor: pointer;
    font-size: 1rem;
  }
  .title {
    font-weight: 600;
    margin: 0.4rem 0 0.2rem;
  }
  .msg,
  .rule,
  .hint {
    margin: 0.2rem 0;
  }
  .rule,
  .hint {
    font-size: 0.8rem;
    opacity: 0.75;
  }
  .wrong {
    text-decoration: line-through;
    text-decoration-color: var(--c);
  }
  .fixes {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    margin-top: 0.3rem;
  }
  .fix {
    border: 1px solid var(--c);
    border-radius: 6px;
    background: var(--surface);
    color: inherit;
    padding: 0.15rem 0.6rem;
    cursor: pointer;
    font: inherit;
    font-weight: 600;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 0.9rem;
    margin-top: 0.6rem;
    font-size: 0.85rem;
  }
  .link {
    background: none;
    border: none;
    padding: 0;
    color: #1e88e5;
    cursor: pointer;
    font: inherit;
    text-decoration: underline;
  }
</style>
