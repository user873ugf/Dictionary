<script lang="ts">
  // Aparência das marcas do corretor no PC inteiro, por tipo de erro: cor,
  // traço da linha, espessura, opacidade e fundo, com uma prévia.
  import { CATEGORIES } from "../grammar";
  import {
    LINE_STYLES,
    cssText,
    defaultStyle,
    markLayers,
    type MarkStyle,
    type UnderlineStyles,
  } from "../underline";

  let {
    styles = $bindable(),
    onchange,
  }: { styles: UnderlineStyles; onchange: () => void } = $props();

  /** Tamanho da palavra de exemplo na prévia. */
  const SAMPLE = { left: 0, top: 0, width: 64, height: 20 };

  function update(id: keyof UnderlineStyles, patch: Partial<MarkStyle>) {
    styles[id] = { ...styles[id], ...patch };
    onchange();
  }

  function reset(id: keyof UnderlineStyles) {
    styles[id] = defaultStyle(id);
    onchange();
  }

  function resetAll() {
    for (const c of CATEGORIES) styles[c.id] = defaultStyle(c.id);
    onchange();
  }
</script>

<div class="list">
  {#each CATEGORIES as c (c.id)}
    {@const s = styles[c.id] ?? defaultStyle(c.id)}
    <fieldset class="row" class:off={!s.visible}>
      <legend>
        <label class="toggle">
          <input
            type="checkbox"
            checked={s.visible}
            onchange={(e) => update(c.id, { visible: e.currentTarget.checked })}
          />
          {c.label}
        </label>
        <span class="preview" aria-hidden="true">
          {#each markLayers(s, SAMPLE) as l, i (i)}
            <span
              class="layer"
              style={cssText(l.css)}
              style:left={`${l.left}px`}
              style:top={`${l.top}px`}
              style:width={`${l.width}px`}
              style:height={`${l.height}px`}
            ></span>
          {/each}
          <span class="word">exenplo</span>
        </span>
      </legend>
      <div class="controls">
        <label>
          Cor
          <input
            type="color"
            value={s.color}
            disabled={!s.visible}
            oninput={(e) => update(c.id, { color: e.currentTarget.value })}
          />
        </label>
        <label>
          Linha
          <select
            value={s.line}
            disabled={!s.visible}
            onchange={(e) => update(c.id, { line: e.currentTarget.value as MarkStyle["line"] })}
          >
            {#each LINE_STYLES as l (l.id)}
              <option value={l.id}>{l.label}</option>
            {/each}
          </select>
        </label>
        <label>
          Espessura {s.thickness}px
          <input
            type="range"
            min="1"
            max="6"
            value={s.thickness}
            disabled={!s.visible || s.line === "none"}
            oninput={(e) => update(c.id, { thickness: Number(e.currentTarget.value) })}
          />
        </label>
        <label>
          Opacidade da linha {s.line_opacity}%
          <input
            type="range"
            min="0"
            max="100"
            step="5"
            value={s.line_opacity}
            disabled={!s.visible || s.line === "none"}
            oninput={(e) => update(c.id, { line_opacity: Number(e.currentTarget.value) })}
          />
        </label>
        <label class="inline">
          <input
            type="checkbox"
            checked={s.background}
            disabled={!s.visible}
            onchange={(e) => update(c.id, { background: e.currentTarget.checked })}
          />
          Fundo
        </label>
        <label>
          Opacidade do fundo {s.background_opacity}%
          <input
            type="range"
            min="0"
            max="100"
            step="5"
            value={s.background_opacity}
            disabled={!s.visible || !s.background}
            oninput={(e) => update(c.id, { background_opacity: Number(e.currentTarget.value) })}
          />
        </label>
        <button type="button" class="link" onclick={() => reset(c.id)}>Padrão</button>
      </div>
    </fieldset>
  {/each}
</div>
<button type="button" class="reset" onclick={resetAll}>Restaurar aparência padrão</button>

<style>
  .list {
    display: grid;
    gap: 0.6rem;
  }
  .row {
    border: 1px solid color-mix(in srgb, currentColor 15%, transparent);
    border-radius: 8px;
    padding: 0.5rem 0.8rem 0.7rem;
    margin: 0;
  }
  .row.off .controls {
    opacity: 0.5;
  }
  legend {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0 0.3rem;
  }
  .toggle,
  .inline {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    cursor: pointer;
  }
  .toggle {
    font-weight: 600;
  }
  .preview {
    position: relative;
    display: inline-block;
    width: 64px;
    height: 20px;
    line-height: 20px;
    text-align: center;
  }
  .preview .word {
    position: relative;
  }
  .layer {
    position: absolute;
    box-sizing: border-box;
    pointer-events: none;
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1.2rem;
    font-size: 0.9rem;
  }
  .controls label:not(.inline) {
    display: grid;
    gap: 0.15rem;
  }
  .controls select {
    font: inherit;
  }
  .link {
    background: none;
    border: none;
    color: inherit;
    text-decoration: underline;
    cursor: pointer;
    opacity: 0.7;
    font: inherit;
  }
  .reset {
    margin-top: 0.8rem;
    font: inherit;
    padding: 0.4rem 0.9rem;
    border-radius: 8px;
    cursor: pointer;
    background: transparent;
    color: inherit;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
  }
</style>
