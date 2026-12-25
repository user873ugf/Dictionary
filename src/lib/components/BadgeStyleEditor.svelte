<script lang="ts">
  // Aparência do selo "N erros" do corretor no PC inteiro, com uma prévia.
  import {
    CONTENTS,
    FILLS,
    POSITIONS,
    SHAPES,
    badgeBox,
    badgeColors,
    badgeLabel,
    defaultBadge,
    type BadgeStyle,
  } from "../badge";

  let {
    badge = $bindable(),
    errorColor,
    onchange,
  }: {
    badge: BadgeStyle;
    /** Cor de um erro de ortografia, para a prévia da cor automática. */
    errorColor: string;
    onchange: () => void;
  } = $props();

  /** Erros do selo de exemplo. */
  const COUNT = 3;

  const colors = $derived(badgeColors(badge, errorColor));
  const box = $derived(badgeBox(badge, COUNT));
  const label = $derived(badgeLabel(badge, COUNT));

  function update(patch: Partial<BadgeStyle>) {
    badge = { ...badge, ...patch };
    onchange();
  }
</script>

{#snippet choice<K extends keyof BadgeStyle>(
  name: string,
  key: K,
  options: { id: BadgeStyle[K]; label: string }[],
)}
  <label>
    {name}
    <select
      value={badge[key]}
      disabled={!badge.visible}
      onchange={(e) => update({ [key]: e.currentTarget.value } as Partial<BadgeStyle>)}
    >
      {#each options as option (option.id)}
        <option value={option.id}>{option.label}</option>
      {/each}
    </select>
  </label>
{/snippet}

<div class="editor" class:off={!badge.visible}>
  <div class="head">
    <label class="inline strong">
      <input
        type="checkbox"
        checked={badge.visible}
        onchange={(e) => update({ visible: e.currentTarget.checked })}
      />
      Mostrar o selo
    </label>
    <span class="stage" aria-hidden="true">
      {#if badge.visible}
        <span
          class="badge"
          style:width={`${box.width}px`}
          style:height={`${box.height}px`}
          style:border-radius={`${box.radius}px`}
          style:gap={`${box.height * 0.21}px`}
          style:font-size={`${box.height * 0.465}px`}
          style:opacity={badge.opacity / 100}
          style:background={colors.background}
          style:border-color={colors.border}
          style:color={colors.text}
        >
          <span
            class="dot"
            style:width={`${box.height * 0.32}px`}
            style:height={`${box.height * 0.32}px`}
            style:background={colors.dot}
          ></span>{label}
        </span>
      {/if}
    </span>
  </div>

  <div class="controls">
    <label>
      Cor
      <select
        value={badge.auto_color ? "auto" : "custom"}
        disabled={!badge.visible}
        onchange={(e) => update({ auto_color: e.currentTarget.value === "auto" })}
      >
        <option value="auto">A do tipo de erro</option>
        <option value="custom">Escolher</option>
      </select>
    </label>
    {#if !badge.auto_color}
      <label>
        Cor escolhida
        <input
          type="color"
          value={badge.color}
          disabled={!badge.visible}
          oninput={(e) => update({ color: e.currentTarget.value })}
        />
      </label>
    {/if}
    {@render choice("Fundo", "fill", FILLS)}
    {@render choice("Formato", "shape", SHAPES)}
    {@render choice("Conteúdo", "content", CONTENTS)}
    {@render choice("Lugar", "position", POSITIONS)}
    <label>
      Tamanho {badge.size}px
      <input
        type="range"
        min="18"
        max="40"
        step="2"
        value={badge.size}
        disabled={!badge.visible}
        oninput={(e) => update({ size: Number(e.currentTarget.value) })}
      />
    </label>
    <label>
      Opacidade {badge.opacity}%
      <input
        type="range"
        min="20"
        max="100"
        step="5"
        value={badge.opacity}
        disabled={!badge.visible}
        oninput={(e) => update({ opacity: Number(e.currentTarget.value) })}
      />
    </label>
    <label class="inline">
      <input
        type="checkbox"
        checked={badge.border}
        disabled={!badge.visible}
        onchange={(e) => update({ border: e.currentTarget.checked })}
      />
      Borda
    </label>
    <button type="button" class="link" onclick={() => update(defaultBadge())}>Padrão</button>
  </div>
</div>

<style>
  .editor {
    border: 1px solid color-mix(in srgb, currentColor 15%, transparent);
    border-radius: 8px;
    padding: 0.6rem 0.8rem 0.8rem;
  }
  .editor.off .controls {
    opacity: 0.5;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 1.2rem;
    /* A prévia maior cabe sem empurrar os controles. */
    min-height: 44px;
    margin-bottom: 0.4rem;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    border: 1px solid;
    font-family: sans-serif;
    font-weight: 600;
    line-height: 1;
    white-space: nowrap;
  }
  .dot {
    border-radius: 50%;
    flex: none;
  }
  .strong {
    font-weight: 600;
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
  .inline {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    cursor: pointer;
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
</style>
