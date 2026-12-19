// Chamadas ao núcleo Rust. Mantém os tipos espelhados de `src-tauri/src/*.rs`.
import { invoke, isTauri } from "@tauri-apps/api/core";

export type QueryKind = "empty" | "lookup" | "sentence";
export type Action = "translate" | "dictionary";
export type Page = "home" | "translate" | "history" | "favorites" | "settings" | "about";

export interface Shortcuts {
  translate: string;
  dictionary: string;
}

export interface Settings {
  shortcuts: Shortcuts;
  target_language: string;
  packs: { source: string; target: string }[];
  data_sources: "open_only" | "allow_licensed";
  autostart: boolean;
  save_history: boolean;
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
  bilingual: { source: Language; target: Language; path: string; entries: number }[];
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

// ---- Histórico, favoritos e pronúncia (fase 6). Espelha `src-tauri/src/library.rs`. ----

export type ItemKind = "word" | "sentence";
export type Origin = "popup" | "main";

export interface HistoryItem {
  text: string;
  kind: ItemKind;
  origin: Origin;
  /** Milissegundos desde 1970. */
  at: number;
}

export interface Favorite {
  text: string;
  kind: ItemKind;
  added: number;
}

export function getHistory(): Promise<HistoryItem[]> {
  return invoke<HistoryItem[]>("get_history");
}

/** Guarda a consulta (o Rust ignora se o histórico estiver desligado). */
export function recordHistory(text: string, origin: Origin): Promise<void> {
  return invoke("record_history", { text, origin });
}

export function removeHistory(text: string): Promise<void> {
  return invoke("remove_history", { text });
}

export function clearHistory(): Promise<void> {
  return invoke("clear_history");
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

export function conjugate(language: Language, lemma: string): Promise<Conjugation | null> {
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
