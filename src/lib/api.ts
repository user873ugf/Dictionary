// Chamadas ao núcleo Rust. Mantém os tipos espelhados de `src-tauri/src/*.rs`.
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { UnderlineStyles } from "./underline";

export type QueryKind = "empty" | "lookup" | "sentence";
export type Action = "translate" | "dictionary" | "check";
export type Page =
  | "home"
  | "translate"
  | "check"
  | "history"
  | "favorites"
  | "settings"
  | "about";

export interface Shortcuts {
  translate: string;
  dictionary: string;
  check: string;
}

export interface GrammarSettings {
  start_with_app: boolean;
  picky: boolean;
  portuguese_variant: string;
  english_variant: string;
  /** Idiomas em que o usuário escreve ("pt", "en", "es", "fr", "de", "it"). */
  languages: string[];
}

/** Corretor no PC inteiro (fase 8B). */
export interface MonitorSettings {
  enabled: boolean;
  /** Executáveis que nunca são lidos ("KeePass.exe"). */
  excluded_apps: string[];
  /** Tempo parado antes de verificar (ms). */
  idle_ms: number;
  /** Aparência das marcas de cada tipo de erro. */
  underline: UnderlineStyles;
  /** Ler a imagem do campo (OCR) quando o app não informa a posição das palavras. */
  ocr: boolean;
}

export interface Settings {
  shortcuts: Shortcuts;
  target_language: string;
  packs: { source: string; target: string }[];
  data_sources: "open_only" | "allow_licensed";
  autostart: boolean;
  save_history: boolean;
  grammar: GrammarSettings;
  monitor: MonitorSettings;
  /** Servidor MCP para o Claude Desktop e outros assistentes. */
  mcp: McpAccess;
}

export type McpAccess = "off" | "read_only" | "read_write";

/** Um `claude_desktop_config.json` encontrado no PC (veja `src-tauri/src/mcp.rs`). */
export interface ClaudeConfig {
  path: string;
  exists: boolean;
  configured: boolean;
  outdated: boolean;
}

export interface McpView {
  access: McpAccess;
  listening: boolean;
  error: string | null;
  command: string;
  args: string[];
  config_snippet: string;
  claude_configs: ClaudeConfig[];
}

export function mcpStatus(): Promise<McpView> {
  return invoke<McpView>("mcp_status");
}

/** Põe o servidor no Claude Desktop. Devolve os arquivos gravados. */
export function mcpAddToClaude(): Promise<string[]> {
  return invoke<string[]>("mcp_add_to_claude");
}

export interface AppInfo {
  name: string;
  version: string;
  os: string;
  selection_backend: string;
  settings: Settings;
}

export interface Issue {
  field: Action;
  message: string;
}

/** Erros impedem salvar; avisos só informam. */
export interface Report {
  errors: Issue[];
  warnings: Issue[];
}

export interface SettingsView {
  settings: Settings;
  defaults: Settings;
  status: Report;
  autostart_enabled: boolean | null;
  os: string;
}

export interface CaptureResult {
  id: number;
  action: Action;
  text: string | null;
  method: "ui_automation" | "clipboard" | "primary_selection" | null;
  truncated: boolean;
  kind: QueryKind;
  error: string | null;
  elapsed_ms: number;
}

export { isTauri };

export function getAppInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("get_app_info");
}

export function classifyQuery(text: string): Promise<QueryKind> {
  return invoke<QueryKind>("classify_query", { text });
}

export function getSettings(): Promise<SettingsView> {
  return invoke<SettingsView>("get_settings");
}

export function checkShortcuts(shortcuts: Shortcuts): Promise<Report> {
  return invoke<Report>("check_shortcuts", { shortcuts });
}

/** Resolve com os avisos; rejeita com um `Report` de erros. */
export function saveSettings(settings: Settings): Promise<Report> {
  return invoke<Report>("save_settings", { settings });
}

export function setShortcutsPaused(paused: boolean): Promise<void> {
  return invoke("set_shortcuts_paused", { paused });
}

export function getLastCapture(): Promise<CaptureResult | null> {
  return invoke<CaptureResult | null>("get_last_capture");
}

export function hidePopup(): Promise<void> {
  return invoke("hide_popup");
}

export function openMain(page: Page): Promise<void> {
  return invoke("open_main", { page });
}

/** Abre a janela principal já buscando o texto. */
export function openSearch(text: string): Promise<void> {
  return invoke("open_search", { text });
}

export function isReport(value: unknown): value is Report {
  return (
    typeof value === "object" &&
    value !== null &&
    Array.isArray((value as Report).errors) &&
    Array.isArray((value as Report).warnings)
  );
}

// ---- Dicionário (fase 3). Espelha `crates/dict-core/src/model.rs`. ----

export type Language = "pt" | "en";

export interface Example {
  text: string;
  translation: string | null;
  source: string | null;
}

export interface Sense {
  id: number;
  gloss: string;
  tags: string[];
  form_of: string[];
  examples: Example[];
  synonyms: string[];
  antonyms: string[];
}

export interface Pronunciation {
  ipa: string | null;
  audio_url: string | null;
  tags: string[];
}

export interface Translation {
  lang: string;
  word: string;
  sense: string | null;
  tags: string[];
}

export interface Entry {
  id: number;
  word: string;
  pos: string;
  pos_title: string | null;
  etymology: string | null;
  tags: string[];
  is_form_of: boolean;
  match: "exact" | "inflection";
  senses: Sense[];
  pronunciations: Pronunciation[];
  synonyms: string[];
  antonyms: string[];
  translations: Translation[];
  /** Sinônimos por sentido, do Open English WordNet (só no inglês). */
  thesaurus: SynonymGroup[];
}

export interface SynonymGroup {
  gloss: string | null;
  words: string[];
}

export interface Inflection {
  form: string;
  lemma: string;
  pos: string;
  tags: string[];
}

export interface Suggestion {
  word: string;
  distance: number;
  same_without_accents: boolean;
}

export interface LookupResult {
  language: Language;
  query: string;
  corrected: string | null;
  entries: Entry[];
  inflections: Inflection[];
  suggestions: Suggestion[];
  elapsed_us: number;
}

export interface DictionaryStatus {
  packs: { language: Language; path: string; words: number }[];
  bilingual: {
    source: Language;
    target: Language;
    path: string;
    entries: number;
  }[];
  errors: string[];
  searched: string[];
  load_ms: number;
}

export interface LookupResponse {
  results: LookupResult[];
  status: DictionaryStatus;
  elapsed_us: number;
}

export interface Completion {
  word: string;
  language: Language;
}

export interface TextHit {
  entry_id: number;
  word: string;
  pos: string;
  gloss: string;
}

export function lookup(text: string): Promise<LookupResponse> {
  return invoke<LookupResponse>("lookup", { text });
}

export function completeWord(prefix: string): Promise<Completion[]> {
  return invoke<Completion[]>("complete_word", { prefix });
}

export function searchDefinitions(
  text: string,
): Promise<{ language: Language; hits: TextHit[] }[]> {
  return invoke("search_definitions", { text });
}

export function dictionaryStatus(): Promise<DictionaryStatus> {
  return invoke<DictionaryStatus>("dictionary_status");
}

// ---- Dicionário bilíngue (fase 4). Espelha `BilingualResult` do dict-core. ----

export interface WordTranslation {
  word: string;
  /** Acepção da palavra de origem ("any thing of any kind"). */
  sense: string | null;
  tags: string[];
  /** Pares de frases dos corpora em que as duas palavras aparecem juntas. */
  freq: number;
  /** `text` no idioma de origem, `translation` no de destino. */
  examples: Example[];
}

export interface BilingualEntry {
  id: number;
  word: string;
  pos: string;
  pos_title: string | null;
  match: "exact" | "inflection";
  freq: number;
  translations: WordTranslation[];
}

export interface BilingualResult {
  source: Language;
  target: Language;
  query: string;
  entries: BilingualEntry[];
  inflections: Inflection[];
  elapsed_us: number;
}

export interface TranslateWordResponse {
  results: BilingualResult[];
  status: DictionaryStatus;
  elapsed_us: number;
}

export function translateWord(text: string): Promise<TranslateWordResponse> {
  return invoke<TranslateWordResponse>("translate_word", { text });
}

// ---- Tradutor de frases (fase 5). Espelha `src-tauri/src/translator.rs`. ----

export interface ModelInfo {
  source: Language;
  target: Language;
  path: string;
  prefix: string | null;
  load_ms: number;
}

export interface TranslatorStatus {
  models: ModelInfo[];
  errors: string[];
  searched: string[];
  load_ms: number;
}

export interface TranslateTextResponse {
  source: Language;
  target: Language;
  translation: string | null;
  error: string | null;
  missing_model: boolean;
  status: TranslatorStatus;
  elapsed_ms: number;
}

/** Traduz uma frase. Sem `source`, o idioma é detectado. */
export function translateText(
  text: string,
  source: Language | null = null,
): Promise<TranslateTextResponse> {
  return invoke<TranslateTextResponse>("translate_text", { text, source });
}

export function translatorStatus(): Promise<TranslatorStatus> {
  return invoke<TranslatorStatus>("translator_status");
}

// ---- Histórico, estatísticas e favoritos. Espelha `src-tauri/src/library.rs`
// e `crates/history-core`. ----

export type ItemKind = "word" | "sentence";
/** Tipo de evento do histórico. */
export type HistoryKind = "lookup" | "translation" | "correction";
export type Origin =
  | "popup"
  | "main"
  | "translate_tab"
  | "file"
  | "checker"
  | "global";

/** Um texto do histórico: a ocorrência mais recente e quantas vezes apareceu. */
export interface HistoryItem {
  id: number;
  kind: HistoryKind;
  origin: Origin;
  text: string;
  is_word: boolean;
  /** Milissegundos desde 1970. */
  at: number;
  count: number;
  lang: string | null;
  target_lang: string | null;
  /** Tradução, ou correção aceita. */
  result: string | null;
  lemma: string | null;
  pos: string | null;
  category: string | null;
}

export interface Favorite {
  text: string;
  kind: ItemKind;
  added: number;
}

export function getHistory(
  kind: HistoryKind | null = null,
  filter: string | null = null,
): Promise<HistoryItem[]> {
  return invoke<HistoryItem[]>("get_history", { kind, filter });
}

/**
 * Guarda uma consulta do popup ou da busca (o Rust ignora se o histórico
 * estiver desligado). `kind`: "lookup" na aba Dicionário, "translation" na
 * aba Tradução; frases contam sempre como tradução.
 */
export function recordHistory(
  text: string,
  origin: Origin,
  kind: HistoryKind = "lookup",
): Promise<number | null> {
  return invoke("record_history", { text, origin, kind });
}

export interface NewTranslation {
  text: string;
  result: string | null;
  source: string | null;
  target: string | null;
  origin: Origin;
}

/** Tradução da aba Traduzir (texto ou arquivo). */
export function recordTranslation(
  translation: NewTranslation,
): Promise<number | null> {
  return invoke("record_translation", { translation });
}

export type ErrorCategory =
  | "spelling"
  | "grammar"
  | "punctuation"
  | "typography"
  | "confused_words"
  | "style"
  | "other";

export interface NewCorrection {
  /** "pt-BR", "en-US"... */
  language: string;
  category: ErrorCategory | string;
  rule_id: string;
  /** Descrição da regra. */
  rule: string;
  /** Trecho marcado. */
  error: string;
  /** Frase em que o erro apareceu. */
  context: string;
  replacement: string | null;
  origin: Origin;
}

/** Erro do corretor. Resolve com o id da linha (`null` se o histórico estiver desligado). */
export function recordCorrection(
  correction: NewCorrection,
): Promise<number | null> {
  return invoke("record_correction", { correction });
}

/** Marca a sugestão aceita num erro já gravado (`null` desfaz). */
export function setCorrectionReplacement(
  id: number,
  replacement: string | null,
): Promise<void> {
  return invoke("set_correction_replacement", { id, replacement });
}

/** Tira um texto do histórico (de um tipo, ou de todos com `null`). */
export function removeHistory(
  text: string,
  kind: HistoryKind | null = null,
): Promise<void> {
  return invoke("remove_history", { text, kind });
}

/** Apaga o histórico de um tipo, ou tudo com `null` (as estatísticas vão junto). */
export function clearHistory(kind: HistoryKind | null = null): Promise<void> {
  return invoke("clear_history", { kind });
}

export interface StatsQuery {
  since: number | null;
  /** Minutos a somar ao UTC para ter a hora local (UTC-3 = -180). */
  tz_offset_min: number;
  limit: number;
  /** 1 = tendência por dia, 7 = por semana. */
  bucket_days: number;
}

export interface Stats {
  totals: {
    lookups: number;
    translations: number;
    corrections: number;
    distinct_words: number;
    accepted_corrections: number;
  };
  top_words: {
    text: string;
    count: number;
    lemma: string | null;
    pos: string | null;
    lang: string | null;
  }[];
  top_translations: {
    text: string;
    count: number;
    is_word: boolean;
    result: string | null;
    lang: string | null;
    target_lang: string | null;
  }[];
  parts_of_speech: { label: string; count: number }[];
  error_categories: { label: string; count: number }[];
  top_errors: {
    text: string;
    count: number;
    category: string | null;
    rule: string | null;
    message: string | null;
    correction: string | null;
  }[];
  error_trend: { start: number; category: string; count: number }[];
  first_at: number | null;
}

export function getStats(query: StatsQuery): Promise<Stats> {
  return invoke<Stats>("get_stats", { query });
}

export function getFavorites(): Promise<Favorite[]> {
  return invoke<Favorite[]>("get_favorites");
}

/** Resolve com `true` se o texto ficou nos favoritos. */
export function setFavorite(text: string, on: boolean): Promise<boolean> {
  return invoke<boolean>("set_favorite", { text, on });
}

/** Bytes do áudio de pronúncia (do cache ou baixado do Wikimedia Commons). */
export function pronunciationAudio(url: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("pronunciation_audio", { url });
}

// ---- Conjugação (aba Traduzir / verbete). Espelha `Conjugation` do dict-core. ----

export interface VerbForm {
  form: string;
  tags: string[];
}

export interface Conjugation {
  language: Language;
  lemma: string;
  forms: VerbForm[];
  /** `false` num pacote antigo, sem a tabela `verb_forms`. */
  complete: boolean;
}

export function conjugate(
  language: Language,
  lemma: string,
): Promise<Conjugation | null> {
  return invoke<Conjugation | null>("conjugate", { language, lemma });
}

// ---- Arquivos da aba Traduzir. Espelha `src-tauri/src/documents.rs`. ----

export type DocumentFormat = "text" | "docx" | "pdf";

export interface LoadedDocument {
  name: string;
  format: DocumentFormat;
  text: string;
}

/** Extensões aceitas (iguais às do crate `doc-text`). */
export const DOCUMENT_EXTENSIONS = [
  "txt",
  "md",
  "markdown",
  "srt",
  "vtt",
  "csv",
  "tsv",
  "log",
  "docx",
  "pdf",
];

/** Lê o texto de um arquivo; os bytes vão direto, sem virar JSON. */
export async function readDocument(file: File): Promise<LoadedDocument> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  return invoke<LoadedDocument>("read_document", bytes, {
    headers: { "x-file-name": encodeURIComponent(file.name) },
  });
}

/** Salva a tradução em Downloads; resolve com o caminho do arquivo. */
export function saveTranslation(
  sourceName: string,
  targetLabel: string,
  text: string,
): Promise<string> {
  return invoke<string>("save_translation", { sourceName, targetLabel, text });
}

/** Idioma provável do texto, ou `null` se não der para saber. */
export function detectLanguage(text: string): Promise<Language | null> {
  return invoke<Language | null>("detect_language", { text });
}

// ---- Flashcards (exportação das Estatísticas e baralhos) ----

/** De onde veio o cartão; `manual` = montado à mão. */
export type CardSource =
  | "lookups"
  | "translations"
  | "favorites"
  | "errors"
  | "manual";

export interface Card {
  front: string;
  back: string;
  example: string | null;
  /** Classe gramatical como no dicionário (`verb`, `noun`...). */
  pos: string | null;
  lang: string | null;
  source: CardSource;
  /** Vezes que apareceu no histórico no período. */
  count: number;
  /** Etiquetas extras (a fonte e o idioma entram sozinhos no CSV). */
  tags: string[];
}

export interface ExportQuery {
  sources: CardSource[];
  since: number | null;
  until: number | null;
  min_count: number;
  limit: number;
}

export interface CardSet {
  cards: Card[];
  /** Itens sem verso (palavra sem verbete, frase sem tradução guardada). */
  skipped: number;
}

export interface CsvOptions {
  /** Cabeçalhos do Anki e campos em HTML. */
  anki_header: boolean;
  /** Baralho de destino no Anki. */
  deck: string | null;
}

export interface DeckSummary {
  id: number;
  name: string;
  cards: number;
  created: number;
  updated: number;
}

export interface SavedCard extends Card {
  id: number;
  deck_id: number;
  created: number;
}

export function flashcardsPreview(query: ExportQuery): Promise<CardSet> {
  return invoke<CardSet>("flashcards_preview", { query });
}

/** Salva os cartões como CSV na pasta Downloads; resolve com o caminho. */
export function flashcardsSaveCsv(
  name: string,
  cards: Card[],
  options: CsvOptions,
): Promise<string> {
  return invoke<string>("flashcards_save_csv", { name, cards, options });
}

export function decksList(): Promise<DeckSummary[]> {
  return invoke<DeckSummary[]>("decks_list");
}

export function deckCreate(name: string, cards: Card[]): Promise<DeckSummary> {
  return invoke<DeckSummary>("deck_create", { name, cards });
}

/** Resolve com quantos cartões entraram (os repetidos ficam de fora). */
export function deckAddCards(deckId: number, cards: Card[]): Promise<number> {
  return invoke<number>("deck_add_cards", { deckId, cards });
}

export function deckCards(deckId: number): Promise<SavedCard[]> {
  return invoke<SavedCard[]>("deck_cards", { deckId });
}

export function deckRename(deckId: number, name: string): Promise<DeckSummary> {
  return invoke<DeckSummary>("deck_rename", { deckId, name });
}

export function deckDelete(deckId: number): Promise<boolean> {
  return invoke<boolean>("deck_delete", { deckId });
}

export function deckUpdateCard(cardId: number, card: Card): Promise<boolean> {
  return invoke<boolean>("deck_update_card", { cardId, card });
}

export function deckRemoveCard(cardId: number): Promise<boolean> {
  return invoke<boolean>("deck_remove_card", { cardId });
}

/** Salva o baralho como CSV na pasta Downloads; resolve com o caminho. */
export function deckSaveCsv(
  deckId: number,
  options: CsvOptions,
): Promise<string> {
  return invoke<string>("deck_save_csv", { deckId, options });
}
