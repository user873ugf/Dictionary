<script lang="ts">
  // Camada do corretor no PC inteiro: só desenha uma onda sob cada erro.
  // A janela é transparente e não recebe cliques; o Rust a põe sobre o campo
  // em que o usuário digita e manda os retângulos em pixels físicos.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { categoryInfo, type Category } from "./lib/grammar";

  interface Mark {
    index: number;
    category: Category;
    rects: { left: number; top: number; width: number; height: number }[];
  }

  let marks = $state<Mark[]>([]);
  let scale = $state(window.devicePixelRatio || 1);

  void listen<Mark[]>("overlay-marks", (e) => {
    scale = window.devicePixelRatio || 1;
    marks = e.payload;
  });
  // A janela pode abrir depois do primeiro aviso: pede o que já existe.
  void invoke<Mark[]>("overlay_marks").then((m) => {
    if (marks.length === 0) marks = m;
  });
</script>

{#each marks as m (m.index)}
  {#each m.rects as r, i (i)}
    <div
      class="wave"
      style:left={`${r.left / scale}px`}
      style:top={`${(r.top + r.height) / scale - 3}px`}
      style:width={`${r.width / scale}px`}
      style:--c={categoryInfo(m.category).color}
    ></div>
  {/each}
{/each}

<style>
  .wave {
    position: fixed;
    height: 5px;
    pointer-events: none;
    /* Onda desenhada com dois gradientes, como o sublinhado do corretor do navegador. */
    background:
      radial-gradient(circle at 2px 0, transparent 1.6px, var(--c) 1.7px, var(--c) 2.4px, transparent 2.5px) 0 0 / 4px 5px repeat-x;
    opacity: 0.95;
  }
</style>
