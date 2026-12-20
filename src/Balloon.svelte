<script lang="ts">
  // Balão do corretor no PC inteiro: explica o erro em que o usuário clicou.
  // Não corrige nada no app; dá a correção para copiar, o link para o verbete
  // e as ações do dicionário pessoal.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { openSearch } from "./lib/api";
  import {
    categoryInfo,
    grammarSetRule,
    grammarSetWord,
    languageLabel,
    type GrammarIssue,
  } from "./lib/grammar";

  let issue = $state<GrammarIssue | null>(null);
  let copied = $state<string | null>(null);

  void listen<{ issue: GrammarIssue }>("balloon-issue", (e) => {
    issue = e.payload.issue;
    copied = null;
  });
  // A janela pode abrir depois do primeiro aviso: pede o erro atual.
  void invoke<{ issue: GrammarIssue } | null>("balloon_issue").then((b) => {
    if (b && !issue) issue = b.issue;
  });

  const cat = $derived(issue ? categoryInfo(issue.category) : null);
  /** Palavra a abrir no dicionário: a sugestão, numa palavra só; senão o trecho. */
  const lookupWord = $derived.by(() => {
    if (!issue) return "";
    const fix = issue.replacements[0];
    if (issue.category === "spelling" && fix && !fix.includes(" ")) return fix;
    return issue.error.trim();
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
    await invoke("monitor_recheck");
  }

  async function disableRule() {
    if (!issue) return;
    await grammarSetRule(issue.rule_id, issue.rule || issue.message, true);
    await invoke("monitor_recheck");
  }

  function lookup() {
    if (lookupWord) void openSearch(lookupWord);
    close();
  }
</script>

{#if issue && cat}
  <article style:--c={cat.color}>
    <header>
      <span class="tag">{cat.label}</span>
      <span class="lang">{languageLabel(issue.language)}</span>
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
    height: 100vh;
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
