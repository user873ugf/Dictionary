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
  import { parseAppList } from "../monitor";
  import BadgeStyleEditor from "./BadgeStyleEditor.svelte";
  import CorrectorMissing from "./CorrectorMissing.svelte";
  import McpConnect from "./McpConnect.svelte";
  import ShortcutInput from "./ShortcutInput.svelte";
  import UnderlineStyleEditor from "./UnderlineStyleEditor.svelte";
  import { defaultBadge } from "../badge";
  import { defaultStyles, styleFor } from "../underline";

  let view = $state<SettingsView | null>(null);
  let draft = $state<Settings | null>(null);
  let check = $state<Report>({ errors: [], warnings: [] });
  let saved = $state<string | null>(null);
  let saving = $state(false);
  let loadError = $state<string | null>(null);

  const MCP_MODES: { value: Settings["mcp"]; label: string; help: string }[] = [
    { value: "off", label: "Desligado", help: "Nenhum assistente acessa o app." },
    {
      value: "read_only",
      label: "Somente leitura",
      help: "Lê o histórico, as estatísticas, e os favoritos; busca, traduz e corrige.",
    },
    {
      value: "read_write",
      label: "Leitura e escrita",
      help: "Também salva favoritos e exporta o CSV de flashcards para o Anki.",
    },
  ];

  /** Idiomas que o detector de idioma do corretor conhece. */
  const WRITING_LANGUAGES: { code: string; label: string }[] = [
    { code: "pt", label: "Português" },
    { code: "en", label: "Inglês" },
    { code: "es", label: "Espanhol" },
    { code: "fr", label: "Francês" },
    { code: "de", label: "Alemão" },
    { code: "it", label: "Italiano" },
  ];

  function toggleLanguage(code: string, on: boolean) {
    if (!draft) return;
    const current = draft.grammar.languages;
    const next = on ? [...current.filter((c) => c !== code), code] : current.filter((c) => c !== code);
    // Pelo menos um idioma fica ligado.
    if (next.length === 0) return;
    draft.grammar.languages = WRITING_LANGUAGES.map((l) => l.code).filter((c) => next.includes(c));
    saved = null;
  }

  function setExcludedApps(text: string) {
    if (!draft) return;
    draft.monitor.excluded_apps = parseAppList(text);
    saved = null;
  }

  const ACTIONS: { field: Action; label: string }[] = [
    { field: "translate", label: "Traduzir seleção" },
    { field: "dictionary", label: "Abrir no dicionário" },
    { field: "check", label: "Corrigir seleção" },
  ];

  $effect(() => {
    getSettings()
      .then((v) => {
        view = v;
        draft = structuredClone(v.settings);
        // Configuração antiga, sem a aparência das marcas.
        draft.monitor.underline = { ...defaultStyles(), ...(draft.monitor.underline ?? {}) };
        draft.monitor.badge = { ...defaultBadge(), ...(draft.monitor.badge ?? {}) };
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
      Iniciar com o sistema (fica só na bandeja)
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

  <section class="card">
    <h2>Corretor</h2>
    <label class="toggle">
      <input
        type="checkbox"
        bind:checked={draft.grammar.start_with_app}
        onchange={() => (saved = null)}
      />
      Abrir o corretor junto com o app
    </label>
    <p class="help after">
      Desligado, o corretor só abre na primeira verificação (alguns segundos a mais) e o app usa
      menos memória até lá. Vale a partir da próxima vez que o app abrir.
    </p>
    <label class="toggle spaced">
      <input type="checkbox" bind:checked={draft.grammar.picky} onchange={() => (saved = null)} />
      Modo rigoroso (mais regras de estilo e tipografia)
    </label>
    <div class="variants">
      <label>
        Português
        <select bind:value={draft.grammar.portuguese_variant} onchange={() => (saved = null)}>
          <option value="pt-BR">Brasil</option>
          <option value="pt-PT">Portugal</option>
          <option value="pt-AO">Angola</option>
          <option value="pt-MZ">Moçambique</option>
        </select>
      </label>
      <label>
        Inglês
        <select bind:value={draft.grammar.english_variant} onchange={() => (saved = null)}>
          <option value="en-US">Estados Unidos</option>
          <option value="en-GB">Reino Unido</option>
          <option value="en-CA">Canadá</option>
          <option value="en-AU">Austrália</option>
          <option value="en-NZ">Nova Zelândia</option>
          <option value="en-ZA">África do Sul</option>
        </select>
      </label>
    </div>
    <p class="help after">Variantes usadas quando o idioma do texto é detectado.</p>
    <h3 class="sub">Idiomas em que você escreve</h3>
    <div class="langs" role="group" aria-label="Idiomas em que você escreve">
      {#each WRITING_LANGUAGES as l (l.code)}
        {@const on = draft.grammar.languages.includes(l.code)}
        <label class="toggle">
          <input
            type="checkbox"
            checked={on}
            disabled={on && draft.grammar.languages.length === 1}
            onchange={(e) => toggleLanguage(l.code, e.currentTarget.checked)}
          />
          {l.label}
        </label>
      {/each}
    </div>
    <p class="help after">
      Com “Detectar idioma”, o corretor descobre o idioma de cada frase entre estes, offline, e
      corrige cada uma no seu idioma: uma mensagem com uma frase em português e outra em inglês não
      vira uma lista de erros. Frases curtas demais (“Ok!”, “Valeu”) seguem o idioma das vizinhas.
      Uma palavra de outro idioma ligado no meio da frase (“deploy”, “feedback”) não é marcada se
      estiver no dicionário dele (há dicionários de português e inglês). Menos idiomas ligados
      deixam a detecção mais certeira.
    </p>
  </section>

  <section class="card">
    <h2>Corretor no PC inteiro</h2>
    <label class="toggle">
      <input type="checkbox" bind:checked={draft.monitor.enabled} onchange={() => (saved = null)} />
      Acompanhar o que eu escrevo em qualquer app e apontar os erros
    </label>
    {#if draft.monitor.enabled}<CorrectorMissing />{/if}
    <p class="help">
      O Brave, o Discord, o Obsidian e outros feitos em Chromium precisam ser abertos com a opção
      <code>--force-renderer-accessibility</code>.
    </p>
    <p class="help after">
      O app lê só o campo em que você está digitando (pela acessibilidade do sistema), quando você
      para de digitar, e corrige cada frase no idioma dela. Não é um registro de teclas: o texto fica
      só na memória, enquanto o campo está em uso, e é descartado; nada vai para o disco nem sai do
      computador. Campos de senha e de cartão ou código e os terminais nunca são lidos. Dá para
      pausar pelo ícone da bandeja. Os erros ficam marcados no próprio app; clique numa palavra
      marcada ou no selo para ver a explicação e a correção. O histórico guarda só o erro (palavra, tipo, regra e correção), sem
      a frase nem o app.
    </p>
    <label class="block">
      Apps que nunca são lidos (um por linha, nome do executável)
      <textarea
        rows="4"
        spellcheck="false"
        value={draft.monitor.excluded_apps.join("\n")}
        onchange={(e) => setExcludedApps(e.currentTarget.value)}
      ></textarea>
    </label>
    <p class="help after">
      Já vêm os gerenciadores de senhas. Para achar o nome de um app, abra-o com o modo de teste
      ligado: o nome aparece na aba Corrigir (ex.: <code>obsidian</code>, <code>brave</code>).
    </p>
    <h3 class="sub">Aparência das marcas</h3>
    <p class="help">
      Escolha como cada tipo de erro aparece no texto. Uma linha reta com fundo leve diferencia as
      marcas deste app da onda vermelha dos outros corretores. Desmarque um tipo para não mostrá-lo.
    </p>
    <UnderlineStyleEditor bind:styles={draft.monitor.underline} onchange={() => (saved = null)} />
    <h3 class="sub">Selo com o número de erros</h3>
    <p class="help">
      É um botão: um clique nele abre as correções. No lugar automático, ele fica no canto da caixa de
      texto e sai da frente quando o texto chega até ele.
    </p>
    <BadgeStyleEditor
      bind:badge={draft.monitor.badge}
      errorColor={styleFor(draft.monitor.underline, "spelling").color}
      onchange={() => (saved = null)}
    />
  </section>

  <section class="card">
    <h2>Claude e assistentes (MCP)</h2>
    <p class="help">
      Deixa o Claude Desktop (e outros assistentes com MCP) usar o app: “cria flashcards com os erros
      que mais cometi este mês”. Tudo roda neste computador; o assistente só chega aos dados enquanto o
      app está aberto.
    </p>
    <div class="modes" role="radiogroup" aria-label="Acesso do MCP">
      {#each MCP_MODES as mode (mode.value)}
        <label class="mode">
          <input
            type="radio"
            name="mcp"
            value={mode.value}
            bind:group={draft.mcp}
            onchange={() => (saved = null)}
          />
          <span><strong>{mode.label}</strong><small>{mode.help}</small></span>
        </label>
      {/each}
    </div>
    <McpConnect saved={view.settings.mcp} />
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
  .spaced {
    margin-top: 0.8rem;
  }
  .block {
    display: grid;
    gap: 0.3rem;
    margin-top: 1rem;
  }
  .block textarea {
    font: inherit;
    font-family: monospace;
  }
  .sub {
    font-size: 1rem;
    margin: 1.2rem 0 0.5rem;
  }
  .langs {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 1.2rem;
  }
  .variants {
    display: flex;
    gap: 1.5rem;
    margin-top: 0.8rem;
  }
  .variants select {
    font: inherit;
    margin-left: 0.4rem;
  }
  .modes {
    display: grid;
    gap: 0.5rem;
  }
  .mode {
    display: flex;
    align-items: flex-start;
    gap: 0.6rem;
    cursor: pointer;
  }
  .mode input {
    margin-top: 0.25rem;
  }
  .mode small {
    display: block;
    opacity: 0.7;
    font-size: 0.88rem;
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
