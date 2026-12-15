// Chamadas ao núcleo Rust. Mantém os tipos espelhados de `src-tauri/src/lib.rs`.
import { invoke, isTauri } from "@tauri-apps/api/core";

export type QueryKind = "empty" | "lookup" | "sentence";

export interface AppInfo {
  name: string;
  version: string;
  os: string;
  selection_backend: string;
  settings: {
    shortcuts: { translate: string; dictionary: string };
    target_language: string;
    packs: { source: string; target: string }[];
    data_sources: "open_only" | "allow_licensed";
    autostart: boolean;
  };
}

export { isTauri };

export function getAppInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("get_app_info");
}

export function classifyQuery(text: string): Promise<QueryKind> {
  return invoke<QueryKind>("classify_query", { text });
}
