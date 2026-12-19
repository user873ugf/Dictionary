<script lang="ts">
  // Estado do servidor MCP e ligação com o Claude Desktop (parte da seção
  // "Claude e assistentes" das Configurações).
  import { mcpAddToClaude, mcpStatus, type McpAccess, type McpView } from "../api";

  /** Modo salvo: recarrega o estado quando muda. */
  let { saved }: { saved: McpAccess } = $props();

  let status = $state<McpView | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  let busy = $state(false);
  let showSnippet = $state(false);

  async function load() {
    try {
      status = await mcpStatus();
      error = null;
    } catch (e) {
      error = String(e);
    }
  }

  $effect(() => {
    void saved;
    void load();
  });

  const configured = $derived(status?.claude_configs.some((c) => c.configured) ?? false);
  const outdated = $derived(status?.claude_configs.some((c) => c.outdated) ?? false);

  async function addToClaude() {
    busy = true;
    message = null;
    error = null;
    try {
      const paths = await mcpAddToClaude();
      message =
        "Pronto. Feche o Claude Desktop pelo ícone da bandeja (Sair, não só a janela) e abra de novo. " +
        `Arquivo atualizado: ${paths.join(", ")}`;
      await load();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function copySnippet() {
    if (!status) return;
    try {
      await navigator.clipboard.writeText(status.config_snippet);
      message = "Configuração copiada.";
    } catch {
      showSnippet = true;
    }
  }
</script>

{#if status}
  {#if saved !== "off"}
    <p class="state" class:ok={status.listening}>
      {status.listening ? "Servidor ligado neste computador." : "O servidor não está ligado."}
      {#if status.error}<span class="issue error">{status.error}</span>{/if}
    </p>
  {/if}

  <div class="connect">
    {#if status.claude_configs.length > 0}
      <button type="button" class="secondary" disabled={busy} onclick={addToClaude}>
        {configured ? "Adicionado ao Claude Desktop ✓" : outdated ? "Atualizar no Claude Desktop" : "Adicionar ao Claude Desktop"}
      </button>
    {/if}
    <button type="button" class="secondary" onclick={copySnippet}>Copiar configuração</button>
    <button type="button" class="link" onclick={() => (showSnippet = !showSnippet)}>
      {showSnippet ? "Esconder" : "Ver"} configuração
    </button>
  </div>
  {#if status.claude_configs.length === 0}
    <p class="help after">
      Não achei o Claude Desktop neste computador. Depois de instalá-lo e abri-lo uma vez, volte aqui
      para adicioná-lo com um clique, ou cole a configuração à mão em outro assistente.
    </p>
  {/if}
  {#if outdated && !configured}
    <p class="issue warning">
      O Claude Desktop aponta para outra cópia do app (o app mudou de pasta). Clique em “Atualizar”.
    </p>
  {/if}
  {#if showSnippet}
    <pre class="snippet">{status.config_snippet}</pre>
    <p class="help after">
      Para outros assistentes: comando <code>{status.command}</code>, argumento
      <code>{status.args.join(" ")}</code>, transporte stdio.
    </p>
  {/if}
{/if}
{#if message}<p class="done" role="status">{message}</p>{/if}
{#if error}<p class="issue error">{error}</p>{/if}

<style>
  .state {
    margin: 0.6rem 0 0;
    font-size: 0.92rem;
    color: #a15c00;
  }
  .state.ok {
    color: #2e7d32;
  }
  .connect {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem;
    margin-top: 0.8rem;
    align-items: center;
  }
  button {
    font: inherit;
    padding: 0.4rem 0.9rem;
    border-radius: 8px;
    cursor: pointer;
  }
  .secondary {
    background: transparent;
    color: inherit;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
  }
  .secondary:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .link {
    background: none;
    border: none;
    color: #2f6fde;
    padding: 0.4rem 0.2rem;
  }
  .snippet {
    margin: 0.8rem 0 0;
    padding: 0.7rem 0.9rem;
    border-radius: 8px;
    background: color-mix(in srgb, currentColor 7%, transparent);
    font-size: 0.85rem;
    overflow-x: auto;
    user-select: text;
  }
  .help {
    opacity: 0.7;
    font-size: 0.92rem;
    margin: 0.5rem 0 0;
  }
  .issue {
    display: block;
    margin: 0.35rem 0 0;
    font-size: 0.9rem;
  }
  .error {
    color: #c62828;
  }
  .warning {
    color: #a15c00;
  }
  .done {
    margin: 0.6rem 0 0;
    font-size: 0.92rem;
    color: #2e7d32;
  }
  @media (prefers-color-scheme: dark) {
    .error {
      color: #ff8a80;
    }
    .warning,
    .state {
      color: #ffcc80;
    }
    .state.ok,
    .done {
      color: #a5d6a7;
    }
  }
</style>
