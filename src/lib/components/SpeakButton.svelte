<script lang="ts">
  // Botão 🔊: toca o áudio da pronúncia ou, sem ele, a voz do sistema.
  import { canUseVoice, speak, type Spoken } from "../speech";

  interface Props {
    spoken: Spoken;
  }

  let { spoken }: Props = $props();
  let playing = $state(false);
  let error = $state<string | null>(null);

  const available = $derived(spoken.audioUrl !== null || canUseVoice());

  export async function play() {
    if (playing || !available) return;
    playing = true;
    error = null;
    try {
      await speak(spoken);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      playing = false;
    }
  }
</script>

{#if available}
  <button
    type="button"
    class="speak"
    class:playing
    title={error ?? (spoken.audioUrl ? "Ouvir a pronúncia" : "Ouvir (voz do sistema)")}
    aria-label="Ouvir a pronúncia"
    onclick={play}
  >
    {#if error}🔇{:else}🔊{/if}
  </button>
{/if}

<style>
  .speak {
    font: inherit;
    font-size: 0.95em;
    line-height: 1;
    color: inherit;
    background: none;
    border: none;
    border-radius: 6px;
    padding: 0.2rem 0.3rem;
    cursor: pointer;
    opacity: 0.75;
  }
  .speak:hover {
    opacity: 1;
    background: color-mix(in srgb, currentColor 10%, transparent);
  }
  .speak.playing {
    opacity: 1;
    color: #2f6fde;
  }
</style>
