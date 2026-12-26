<script lang="ts">
  // Aviso de que o corretor ainda não foi baixado: sem ele, a opção de
  // corrigir no PC inteiro fica ligada mas nada é marcado.
  import { grammarInfo } from "../checker.svelte";
  import { grammarInstall } from "../grammar";

  grammarInfo.start();
  const status = $derived(grammarInfo.status);
</script>

{#if status?.state === "installing"}
  <p class="missing" role="status">
    Baixando o corretor. As marcas começam a aparecer quando ele terminar; o andamento está na aba
    Corrigir.
  </p>
{:else if status && status.install === null}
  <div class="missing" role="status">
    <p>
      <strong>Falta baixar o corretor.</strong> Sem ele, nenhum erro é marcado
      ({status.download_mb} MB, só na primeira vez).
    </p>
    {#if status.install_error}
      <p>A instalação falhou: {status.install_error}</p>
    {/if}
    <button type="button" onclick={() => grammarInstall()}>Baixar agora</button>
  </div>
{/if}

<style>
  .missing {
    border-left: 3px solid #ef8e00;
    padding: 0.2rem 0 0.2rem 0.7rem;
    margin: 0.6rem 0;
  }
  .missing p {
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
</style>
