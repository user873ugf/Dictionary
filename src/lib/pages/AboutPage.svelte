<script lang="ts">
  // Sobre: como usar, versão e o estado dos dicionários e do tradutor.
  import {
    dictionaryStatus,
    translatorStatus,
    type AppInfo,
    type DictionaryStatus,
    type TranslatorStatus,
  } from "../api";
  import { formatShortcut, languageName, pairLabel } from "../format";

  interface Props {
    info: AppInfo;
  }

  let { info }: Props = $props();

  let dict = $state<DictionaryStatus | null>(null);
  let mt = $state<TranslatorStatus | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    dictionaryStatus()
      .then((s) => (dict = s))
      .catch((e) => (error = String(e)));
    translatorStatus()
      .then((s) => (mt = s))
      .catch((e) => (error = String(e)));
  });
</script>

<h2>Sobre</h2>

<section class="card">
  <h3>Como usar</h3>
  <ul class="howto">
    <li>
      Selecione um texto em qualquer programa e aperte
      <kbd>{formatShortcut(info.settings.shortcuts.translate, info.os)}</kbd> para traduzir ou
      <kbd>{formatShortcut(info.settings.shortcuts.dictionary, info.os)}</kbd> para abrir no dicionário.
    </li>
    <li>
      No popup: <kbd>Ctrl+1</kbd> e <kbd>Ctrl+2</kbd> trocam entre Tradução e Dicionário,
      <kbd>Ctrl+P</kbd> toca a pronúncia, <kbd>Ctrl+D</kbd> guarda nos favoritos, <kbd>Ctrl+L</kbd>
      vai para a caixa de busca, <kbd>Alt+←</kbd> volta, <kbd>Ctrl+O</kbd> abre nesta janela e
      <kbd>Esc</kbd> fecha.
    </li>
    <li>
      A pronúncia gravada vem do Wikimedia Commons: na primeira vez é baixada (precisa de internet)
      e fica guardada; sem gravação, o app usa a voz do sistema.
    </li>
    <li>
      Fechar esta janela só a esconde; o app continua na bandeja. Para sair, use o menu do ícone da
      bandeja.
    </li>
  </ul>
</section>

<section class="card">
  <h3>Ambiente</h3>
  <dl>
    <dt>Versão</dt>
    <dd>{info.version}</dd>
    <dt>Sistema</dt>
    <dd>{info.os}</dd>
    <dt>Captura de seleção</dt>
    <dd>{info.selection_backend}</dd>
    <dt>Dicionários</dt>
    <dd>
      {#if !dict}
        carregando…
      {:else if dict.packs.length === 0}
        nenhum encontrado
      {:else}
        {#each dict.packs as p (p.path)}
          <div>{languageName(p.language)}: {p.words.toLocaleString("pt-BR")} palavras · <code>{p.path}</code></div>
        {/each}
        {#each dict.bilingual as b (b.path)}
          <div>
            {pairLabel(b.source, b.target)}: {b.entries.toLocaleString("pt-BR")} verbetes · <code>{b.path}</code>
          </div>
        {:else}
          <div class="note">
            Sem o bilíngue <code>en-pt.sqlite</code>: gere com
            <code>cargo run -p builder --release -- build en-pt</code>
          </div>
        {/each}
        <div class="note">aberto em {dict.load_ms} ms</div>
      {/if}
      {#each dict?.errors ?? [] as e (e)}<div class="error">{e}</div>{/each}
    </dd>
    <dt>Tradutor</dt>
    <dd>
      {#if !mt}
        carregando…
      {:else if mt.models.length === 0}
        nenhum modelo encontrado (veja a seção “Tradutor” do README)
      {:else}
        {#each mt.models as m (m.path)}
          <div>{pairLabel(m.source, m.target)} · <code>{m.path}</code></div>
        {/each}
        <div class="note">aberto em {mt.load_ms} ms</div>
      {/if}
      {#each mt?.errors ?? [] as e (e)}<div class="error">{e}</div>{/each}
    </dd>
    {#if error}
      <dt>Erro</dt>
      <dd class="error">{error}</dd>
    {/if}
  </dl>
</section>

<section class="card">
  <h3>Fontes e licenças</h3>
  <p class="note">
    Dicionários do Wiktionary (CC BY-SA 4.0) extraídos pelo wiktextract/kaikki.org; frases de exemplo
    do Tatoeba (CC BY 2.0 FR) e do OpenSubtitles (OPUS); tradução pelos modelos OPUS-MT (CC BY 4.0)
    com o CTranslate2; áudios de pronúncia do Wikimedia Commons, com as licenças de cada arquivo.
  </p>
</section>

<style>
  h2 {
    margin: 0 0 1rem;
    font-size: 1.2rem;
  }
  h3 {
    margin: 0 0 0.6rem;
    font-size: 1rem;
  }
  .card {
    background: color-mix(in srgb, currentColor 4%, transparent);
    border-radius: 12px;
    padding: 1rem 1.25rem;
    margin-bottom: 1rem;
  }
  .howto {
    margin: 0;
    padding-left: 1.1rem;
    line-height: 1.8;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.35rem 1.5rem;
    margin: 0;
  }
  dt {
    opacity: 0.7;
  }
  dd {
    margin: 0;
  }
  kbd {
    font-family: ui-monospace, monospace;
    font-size: 0.85em;
    padding: 0.05rem 0.35rem;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    border-radius: 6px;
  }
  code {
    font-size: 0.85em;
    overflow-wrap: anywhere;
  }
  .note {
    opacity: 0.7;
    font-size: 0.9rem;
    margin: 0;
  }
  .error {
    color: #c62828;
  }
</style>
