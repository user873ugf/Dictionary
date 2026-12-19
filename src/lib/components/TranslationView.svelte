<script lang="ts">
  // Tradução de uma frase (fase 5): o sentido (com botão para inverter), a
  // tradução e o texto original. Sem o modelo, explica onde pô-lo.
  import type { TranslateTextResponse } from "../api";
  import { modelDirName, pairLabel } from "../format";

  interface Props {
    response: TranslateTextResponse | null;
    original: string;
    /** Traduzindo agora. */
    busy?: boolean;
    error?: string | null;
    /** Traduzir de novo no sentido contrário. */
    onswap?: () => void;
    /** Mostrar o texto original embaixo da tradução. */
    showOriginal?: boolean;
  }

  let {
    response,
    original,
    busy = false,
    error = null,
    onswap,
    showOriginal = true,
  }: Props = $props();
</script>

<section class="translation">
  {#if response}
    <div class="pair">
      <span>{pairLabel(response.source, response.target)}</span>
      {#if onswap}
        <button
          type="button"
          class="swap"
          title="Traduzir no sentido contrário"
          disabled={busy}
          onclick={() => onswap?.()}>⇄</button
        >
      {/if}
    </div>
  {/if}

  {#if error}
    <p class="error">{error}</p>
  {:else if busy && !response}
    <p class="note">Traduzindo…</p>
  {:else if response?.translation != null}
    <p class="result" class:stale={busy}>{response.translation}</p>
  {:else if response?.missing_model}
    <p class="empty">
      Modelo de tradução {pairLabel(response.source, response.target)} não encontrado.
    </p>
    <p class="note">
      Converta o modelo como explica o README (seção “Tradutor”) e ponha a pasta
      <code>{modelDirName(response.source, response.target)}</code> numa destas pastas:
    </p>
    <ul class="note">
      {#each response.status.searched as dir (dir)}<li><code>{dir}</code></li>{/each}
    </ul>
    {#each response.status.errors as e (e)}<p class="error">{e}</p>{/each}
  {:else if response?.error}
    <p class="error">{response.error}</p>
  {/if}

  {#if showOriginal}
    <blockquote>{original}</blockquote>
  {/if}
</section>

<style>
  .pair {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.8rem;
    opacity: 0.75;
    margin: -0.2rem 0 0.5rem;
  }
  .swap {
    font: inherit;
    color: inherit;
    background: none;
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 999px;
    padding: 0 0.5rem;
    cursor: pointer;
  }
  .swap:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .result {
    margin: 0 0 0.8rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 1.1rem;
    line-height: 1.5;
    user-select: text;
  }
  .result.stale {
    opacity: 0.5;
  }
  blockquote {
    margin: 0;
    padding-left: 0.7rem;
    border-left: 3px solid color-mix(in srgb, currentColor 15%, transparent);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    opacity: 0.7;
    font-size: 0.9rem;
    line-height: 1.45;
    user-select: text;
  }
  .empty {
    margin: 0 0 0.4rem;
    font-weight: 600;
  }
  .note {
    margin: 0.4rem 0 0;
    opacity: 0.7;
    font-size: 0.9rem;
  }
  ul.note {
    padding-left: 1.1rem;
    margin-bottom: 0.6rem;
  }
  code {
    font-size: 0.85em;
    overflow-wrap: anywhere;
  }
  .error {
    color: #c62828;
    font-size: 0.85rem;
  }
</style>
