<script lang="ts">
  // Estrela que liga e desliga um favorito.
  import { library } from "../library.svelte";

  interface Props {
    text: string;
  }

  let { text }: Props = $props();
  const on = $derived(library.isFavorite(text));
  let busy = $state(false);

  export async function toggle() {
    if (busy) return;
    busy = true;
    try {
      await library.toggleFavorite(text);
    } finally {
      busy = false;
    }
  }
</script>

<button
  type="button"
  class="star"
  class:on
  title={on ? "Tirar dos favoritos" : "Guardar nos favoritos"}
  aria-label={on ? "Tirar dos favoritos" : "Guardar nos favoritos"}
  aria-pressed={on}
  onclick={toggle}>{on ? "★" : "☆"}</button
>

<style>
  .star {
    font: inherit;
    font-size: 1.1em;
    line-height: 1;
    color: inherit;
    background: none;
    border: none;
    border-radius: 6px;
    padding: 0.15rem 0.3rem;
    cursor: pointer;
    opacity: 0.7;
  }
  .star:hover {
    opacity: 1;
    background: color-mix(in srgb, currentColor 10%, transparent);
  }
  .star.on {
    opacity: 1;
    color: #e0a100;
  }
</style>
