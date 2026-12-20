<script lang="ts">
  // Camada do corretor no PC inteiro: desenha a linha e o fundo de cada erro
  // com o estilo escolhido em Configurações. A janela é transparente e não
  // recebe cliques; o Rust a põe sobre o campo em que o usuário digita e
  // manda os retângulos em pixels físicos.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import type { Category } from "./lib/grammar";
  import { cssText, markLayers, styleFor, type UnderlineStyles } from "./lib/underline";

  interface Mark {
    index: number;
    category: Category;
    rects: { left: number; top: number; width: number; height: number }[];
  }

  interface MarksPayload {
    marks: Mark[];
    styles: UnderlineStyles;
  }

  let payload = $state<MarksPayload>({ marks: [], styles: {} as UnderlineStyles });
  let scale = $state(window.devicePixelRatio || 1);

  const layers = $derived(
    payload.marks.flatMap((m) => {
      const style = styleFor(payload.styles, m.category);
      return m.rects.flatMap((r, i) =>
        markLayers(style, {
          left: r.left / scale,
          top: r.top / scale,
          width: r.width / scale,
          height: r.height / scale,
        }).map((l, j) => ({ ...l, key: `${m.index}-${i}-${j}` })),
      );
    }),
  );

  void listen<MarksPayload>("overlay-marks", (e) => {
    scale = window.devicePixelRatio || 1;
    payload = e.payload;
  });
  // A janela pode abrir depois do primeiro aviso: pede o que já existe.
  void invoke<MarksPayload>("overlay_marks").then((p) => {
    if (payload.marks.length === 0) payload = p;
  });
</script>

{#each layers as l (l.key)}
  <div
    class="layer"
    style={cssText(l.css)}
    style:left={`${l.left}px`}
    style:top={`${l.top}px`}
    style:width={`${l.width}px`}
    style:height={`${l.height}px`}
  ></div>
{/each}

<style>
  .layer {
    position: fixed;
    box-sizing: border-box;
    pointer-events: none;
  }
</style>
