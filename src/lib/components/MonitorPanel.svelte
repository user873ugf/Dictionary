<script lang="ts">
  // Modo de teste do corretor no PC inteiro (fase 8B): mostra o que o app
  // está lendo agora e os erros de cada verificação, para conferir em quais
  // apps funciona. A lista fica só nesta janela (some ao fechar o app) e não
  // tem o texto nem as frases, só as palavras marcadas.
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy } from "svelte";
  import { isTauri } from "../api";
  import { categoryInfo, languageLabel } from "../grammar";
  import {
    countLanguages,
    describeStatus,
    marksRetry,
    monitorSetEnabled,
    monitorSetPaused,
    monitorStatus,
    type MonitorResult,
    type MonitorStatus,
  } from "../monitor";

  const MAX_RESULTS = 30;

  let status = $state<MonitorStatus | null>(null);
  let results = $state<MonitorResult[]>([]);
  const unlisten: (() => void)[] = [];

  if (isTauri()) {
    void monitorStatus().then((s) => (status = s));
    void listen<MonitorStatus>("monitor-status", (e) => (status = e.payload)).then((u) => unlisten.push(u));
    void listen<MonitorResult>("monitor-result", (e) => {
      results = [e.payload, ...results].slice(0, MAX_RESULTS);
    }).then((u) => unlisten.push(u));
  }
  onDestroy(() => unlisten.forEach((u) => u()));

  function time(ms: number): string {
    return new Date(ms).toLocaleTimeString("pt-BR");
  }

  function languages(r: MonitorResult): string {
    const parts: string[] = [];
    for (const [lang, n] of countLanguages(r.languages)) {
      parts.push(`${lang ? languageLabel(lang) : "não verificadas"}: ${n}`);
    }
    return parts.join(" · ");
  }
</script>

{#if status}
  <details class="card" open>
    <summary>Corretor no PC inteiro: o que está acontecendo</summary>
    <div class="row">
      <span class="dot" class:on={status.enabled && !status.paused} aria-hidden="true"></span>
      <span class="status">{describeStatus(status)}</span>
      {#if status.enabled}
        <button type="button" onclick={() => monitorSetPaused(!status?.paused)}>
          {status.paused ? "Retomar" : "Pausar"}
        </button>
      {/if}
      <button type="button" onclick={() => monitorSetEnabled(!status?.enabled)}>
        {status.enabled ? "Desligar" : "Ligar"}
      </button>
    </div>
    {#if status.marks.state === "building"}
      <p class="note">
        Preparando as marcas para a sua versão do Hyprland. Só acontece uma vez por versão e leva
        cerca de um minuto.
      </p>
    {:else if status.marks.state === "error"}
      <div class="row problem">
        <span class="status">{status.marks.message}</span>
        <button type="button" onclick={() => marksRetry()}>Tentar de novo</button>
      </div>
    {/if}
    <p class="note">
      Escreva em qualquer app (Discord, navegador, Obsidian) e pare de digitar por um
      instante: os erros ficam marcados no próprio app, com um selo que conta quantos são, e cada verificação aparece aqui. Clique
      numa palavra marcada ou no selo para ver a explicação. Nada é corrigido no app. O histórico guarda
      só o erro (palavra, tipo, regra e correção); esta lista some ao fechar o Dicionário.
    </p>
    <p class="note">
      O Brave, o Discord, o Obsidian e outros feitos em Chromium só informam o texto se forem
      abertos com a opção <code>--force-renderer-accessibility</code>.
    </p>
    {#if results.length > 0}
      <div class="row">
        <strong>Verificações</strong>
        <button type="button" class="link" onclick={() => (results = [])}>Limpar lista</button>
      </div>
      <ul class="results">
        {#each results as r (r.at_ms + r.app)}
          <li>
            <div class="head">
              <span>{time(r.at_ms)} · <strong>{r.app}</strong> ({r.control})</span>
              <span class="meta">{r.chars} caracteres · {r.elapsed_ms} ms · {languages(r)}</span>
            </div>
            {#if r.issues.length === 0}
              <p class="ok">Nenhum erro.</p>
            {:else}
              <ul class="issues">
                {#each r.issues as i, n (n)}
                  {@const cat = categoryInfo(i.category)}
                  <li>
                    <span class="tag" style:--c={cat.color}>{cat.label}</span>
                    <span class="err">{i.error}</span>
                    {#if i.replacements.length > 0}→ <span class="fix">{i.replacements[0]}</span>{/if}
                    <span class="meta">({languageLabel(i.language)}) {i.short_message || i.message}</span>
                  </li>
                {/each}
              </ul>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </details>
{/if}

<style>
  .card {
    border: 1px solid color-mix(in srgb, currentColor 12%, transparent);
    border-radius: 10px;
    padding: 0.8rem 1rem;
    margin-top: 1rem;
  }
  summary {
    cursor: pointer;
    font-weight: 600;
  }
  button {
    font: inherit;
    color: inherit;
    background: color-mix(in srgb, currentColor 7%, transparent);
    border: 1px solid color-mix(in srgb, currentColor 15%, transparent);
    border-radius: 6px;
    padding: 0.3rem 0.8rem;
    cursor: pointer;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    margin: 0.5rem 0;
  }
  .status {
    flex: 1;
  }
  .dot {
    width: 0.6rem;
    height: 0.6rem;
    border-radius: 50%;
    background: #9e9e9e;
  }
  .dot.on {
    background: #43a047;
  }
  .problem {
    border-left: 3px solid #e53935;
    padding-left: 0.6rem;
  }
  .note,
  .meta {
    font-size: 0.85rem;
    opacity: 0.7;
  }
  .results,
  .issues {
    list-style: none;
    padding: 0;
    margin: 0;
  }
  .results > li {
    border-top: 1px solid rgba(127, 127, 127, 0.25);
    padding: 0.5rem 0;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0.4rem;
  }
  .issues li {
    margin: 0.25rem 0 0 0.5rem;
  }
  .tag {
    font-size: 0.75rem;
    border-left: 3px solid var(--c);
    padding-left: 0.3rem;
    margin-right: 0.3rem;
  }
  .err {
    text-decoration: underline wavy #e53935;
  }
  .fix {
    font-weight: 600;
  }
  .ok {
    margin: 0.25rem 0 0 0.5rem;
    color: #43a047;
  }
  button.link {
    background: none;
    border: none;
    color: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
</style>
