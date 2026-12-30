<script lang="ts">
  // Liga, nos atalhos do menu, a opção que faz os programas feitos em
  // Chromium informarem o texto.
  import { webAppsSet, webAppsStatus, type WebApps } from "../monitor";

  let status = $state<WebApps | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  /** Acabou de mudar: os programas abertos ainda não sabem. */
  let changed = $state(false);

  $effect(() => {
    webAppsStatus()
      .then((s) => (status = s))
      .catch((e) => (error = String(e)));
  });

  async function set(enabled: boolean) {
    busy = true;
    error = null;
    try {
      status = await webAppsSet(enabled);
      changed = true;
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if status}
  <div class="web">
    {#if status.apps.length === 0}
      <p>Não encontrei no menu nenhum programa feito em Chromium.</p>
    {:else if status.enabled}
      <p>
        <strong>Programas web ligados:</strong>
        {status.apps.join(", ")}.
        {#if changed}Feche cada um por completo e abra de novo pelo menu.{/if}
      </p>
      <button type="button" class="off" disabled={busy} onclick={() => set(false)}>Desligar</button>
    {:else}
      <p>
        <strong>Falta ligar nos programas web.</strong> Eles só informam o texto se abrirem com uma
        opção de acessibilidade, que o Dicionário põe nos atalhos do menu:
        {status.apps.join(", ")}.
      </p>
      <button type="button" disabled={busy} onclick={() => set(true)}>Ligar nos programas web</button>
    {/if}
  </div>
{/if}
{#if error}<p class="error" role="alert">{error}</p>{/if}

<style>
  .web {
    border-left: 3px solid #2f6fde;
    padding: 0.2rem 0 0.2rem 0.7rem;
    margin: 0.6rem 0;
    font-size: 0.95rem;
  }
  .web p {
    margin: 0 0 0.5rem;
  }
  button {
    font: inherit;
    color: #fff;
    background: #2f6fde;
    border: 1px solid #2f6fde;
    border-radius: 6px;
    padding: 0.3rem 0.8rem;
    cursor: pointer;
  }
  button.off {
    color: inherit;
    background: transparent;
    border-color: color-mix(in srgb, currentColor 30%, transparent);
  }
  .error {
    color: #c62828;
  }
</style>
