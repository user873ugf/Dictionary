<script lang="ts">
  import {
    checkShortcuts,
    getSettings,
    isReport,
    saveSettings,
    type Action,
    type Issue,
    type Report,
    type Settings,
    type SettingsView,
  } from "../api";
  import ShortcutInput from "./ShortcutInput.svelte";

  let view = $state<SettingsView | null>(null);
  let draft = $state<Settings | null>(null);
  let check = $state<Report>({ errors: [], warnings: [] });
  let saved = $state<string | null>(null);
  let saving = $state(false);
  let loadError = $state<string | null>(null);

  const ACTIONS: { field: Action; label: string }[] = [
    { field: "translate", label: "Traduzir seleção" },
    { field: "dictionary", label: "Abrir no dicionário" },
  ];

  $effect(() => {
    getSettings()
      .then((v) => {
        view = v;
        draft = structuredClone(v.settings);
        // Mostra logo os problemas do registro feito ao abrir o app.
        check = v.status;
      })
      .catch((e) => (loadError = String(e)));
  });

  const dirty = $derived(
    view !== null && draft !== null && JSON.stringify(view.settings) !== JSON.stringify(draft),
  );

  function issuesFor(field: Action, list: Issue[]): Issue[] {
    return list.filter((i) => i.field === field);
  }

  // Checa conflitos assim que um atalho muda.
  let checkSeq = 0;
  async function recheck() {
    if (!draft) return;
    const seq = ++checkSeq;
    const report = await checkShortcuts($state.snapshot(draft.shortcuts));
    if (seq === checkSeq) check = report;
  }

  function setShortcut(field: Action, value: string) {
    if (!draft) return;
    draft.shortcuts[field] = value;
    saved = null;
    void recheck();
  }

  function restoreDefaults() {
    if (!draft || !view) return;
    draft.shortcuts = structuredClone(view.defaults.shortcuts);
    saved = null;
    void recheck();
  }

  async function save() {
    if (!draft || !view) return;
    saving = true;
    saved = null;
    try {
      const snapshot = $state.snapshot(draft);
      const warnings = await saveSettings(snapshot);
      view.settings = structuredClone(snapshot);
      view.status = { errors: [], warnings: [] };
      check = { errors: [], warnings: warnings.warnings };
      saved = "Configurações salvas.";
    } catch (e) {
      if (isReport(e)) check = e;
      else check = { errors: [{ field: "translate", message: String(e) }], warnings: [] };
    } finally {
      saving = false;
    }
  }
</script>

<section class="card">
  <h2>Atalhos globais</h2>
  <p class="help">
    Clique no atalho e pressione a nova combinação. Funcionam em qualquer programa enquanto o app
    estiver na bandeja.
  </p>

  {#if loadError}
    <p class="error">{loadError}</p>
  {/if}

  {#if draft && view}
    {#each ACTIONS as { field, label } (field)}
      <div class="field">
        <ShortcutInput
          {label}
          value={draft.shortcuts[field]}
          os={view.os}
          invalid={issuesFor(field, check.errors).length > 0}
          onchange={(v) => setShortcut(field, v)}
        />
        {#each issuesFor(field, check.errors) as issue, i (i)}
          <p class="issue error">{issue.message}</p>
        {/each}
        {#each issuesFor(field, check.warnings) as issue, i (i)}
          <p class="issue warning">{issue.message}</p>
        {/each}
      </div>
    {/each}
  {/if}
</section>

{#if draft && view}
  <section class="card">
    <h2>Sistema</h2>
    <label class="toggle">
      <input type="checkbox" bind:checked={draft.autostart} onchange={() => (saved = null)} />
      Iniciar com o {view.os === "windows" ? "Windows" : "sistema"} (fica só na bandeja)
    </label>
    {#if view.autostart_enabled !== null && view.autostart_enabled !== view.settings.autostart}
      <p class="issue warning">
        No sistema, o início automático está {view.autostart_enabled ? "ligado" : "desligado"}.
        Ele é sincronizado ao abrir a versão instalada, ou ao salvar esta tela.
      </p>
    {/if}
  </section>

  <section class="card">
    <h2>Histórico</h2>
    <label class="toggle">
      <input type="checkbox" bind:checked={draft.save_history} onchange={() => (saved = null)} />
      Guardar as consultas no histórico
    </label>
    <p class="help after">
      O histórico fica só neste computador. Desligar não apaga o que já foi guardado; para isso, use
      “Limpar histórico” na página Histórico.
    </p>
  </section>

  <div class="actions">
    <button type="button" class="secondary" onclick={restoreDefaults}>Restaurar atalhos padrão</button>
    <button
      type="button"
      class="primary"
      disabled={!dirty || saving || check.errors.length > 0}
      onclick={save}
    >
      {saving ? "Salvando…" : "Salvar"}
    </button>
  </div>
  {#if saved}
    <p class="saved" role="status">{saved}</p>
  {/if}
{/if}

<style>
  .card {
    background: color-mix(in srgb, currentColor 4%, transparent);
    border-radius: 12px;
    padding: 1rem 1.25rem;
    margin-bottom: 1rem;
  }
  h2 {
    margin: 0 0 0.5rem;
    font-size: 1rem;
  }
  .help {
    margin: 0 0 1rem;
    opacity: 0.7;
    font-size: 0.92rem;
  }
  .help.after {
    margin: 0.5rem 0 0;
  }
  .field {
    margin-bottom: 0.9rem;
  }
  .issue {
    margin: 0.35rem 0 0 12rem;
    font-size: 0.9rem;
  }
  .error {
    color: #c62828;
  }
  .warning {
    color: #a15c00;
  }
  @media (prefers-color-scheme: dark) {
    .error {
      color: #ff8a80;
    }
    .warning {
      color: #ffcc80;
    }
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    cursor: pointer;
  }
  .toggle + .issue {
    margin-left: 0;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.75rem;
  }
  .actions button {
    font: inherit;
    padding: 0.5rem 1rem;
    border-radius: 8px;
    cursor: pointer;
  }
  .primary {
    background: #2f6fde;
    color: white;
    border: 1px solid #2f6fde;
  }
  .primary:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .secondary {
    background: transparent;
    color: inherit;
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
  }
  .saved {
    text-align: right;
    margin: 0.5rem 0 0;
    color: #2e7d32;
  }
</style>
