<script lang="ts">
  // Selo do corretor no PC inteiro: fica no canto do campo em que o usuário
  // digita com o número de erros. Funciona mesmo nos apps que não dão a
  // posição das palavras; um clique abre o balão com a lista dos erros.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { categoryInfo, type Category } from "./lib/grammar";
  import { badgeLabel } from "./lib/monitor";

  interface BadgeCount {
    count: number;
    category: Category;
  }

  let badge = $state<BadgeCount | null>(null);

  void listen<BadgeCount>("badge-count", (e) => (badge = e.payload));
  // A janela pode abrir depois do primeiro aviso: pede o número atual.
  void invoke<BadgeCount | null>("badge_count").then((b) => {
    if (b && !badge) badge = b;
  });
</script>

{#if badge}
  <button
    type="button"
    style:--c={categoryInfo(badge.category).color}
    title="Ver os erros (Dicionário)"
    onclick={() => invoke("badge_open")}
  >
    <span class="dot" aria-hidden="true"></span>
    {badgeLabel(badge.count)}
  </button>
{/if}

<style>
  button {
    width: 100vw;
    height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    border: 1px solid color-mix(in srgb, var(--c) 70%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--c) 14%, #fff);
    color: #222;
    font: 600 0.8rem system-ui, sans-serif;
    cursor: pointer;
    padding: 0 0.5rem;
    white-space: nowrap;
  }
  button:hover {
    background: color-mix(in srgb, var(--c) 26%, #fff);
  }
  .dot {
    width: 0.55rem;
    height: 0.55rem;
    border-radius: 50%;
    background: var(--c);
  }
</style>
