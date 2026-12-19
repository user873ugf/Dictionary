// Favoritos e histórico compartilhados pelos componentes de uma janela.
// O Rust avisa as duas janelas (evento "library-changed") quando algo muda,
// então o popup e a janela principal ficam em sincronia.
import { listen } from "@tauri-apps/api/event";
import {
  getFavorites,
  getHistory,
  isTauri,
  setFavorite,
  type Favorite,
  type HistoryItem,
} from "./api";
import { libraryKey } from "./format";

class Library {
  favorites = $state<Favorite[]>([]);
  history = $state<HistoryItem[]>([]);
  #keys = $derived(new Set(this.favorites.map((f) => libraryKey(f.text))));
  #started = false;

  /** Carrega e passa a ouvir as mudanças (uma vez por janela). */
  start() {
    if (this.#started || !isTauri()) return;
    this.#started = true;
    void this.refresh();
    void listen("library-changed", () => void this.refresh());
  }

  async refresh() {
    const [favorites, history] = await Promise.all([getFavorites(), getHistory()]);
    this.favorites = favorites;
    this.history = history;
  }

  isFavorite(text: string): boolean {
    return this.#keys.has(libraryKey(text));
  }

  async toggleFavorite(text: string): Promise<void> {
    await setFavorite(text, !this.isFavorite(text));
    await this.refresh();
  }
}

export const library = new Library();
