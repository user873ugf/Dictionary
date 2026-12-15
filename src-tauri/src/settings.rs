//! Configurações padrão do app.
//!
//! Tudo que é "decisão padrão fácil de mudar" fica aqui, num lugar só.
//! Na fase 1 estes valores passam a ser salvos e editáveis pelo usuário;
//! por enquanto só servem de padrão.

use dict_core::{DictionaryPack, Language};
use serde::{Deserialize, Serialize};

/// Atalho de traduzir o texto selecionado (formato de acelerador do Tauri).
/// `CommandOrControl` vira Ctrl no Windows/Linux e Cmd no macOS.
pub const DEFAULT_TRANSLATE_SHORTCUT: &str = "CommandOrControl+Alt+T";

/// Atalho de abrir o texto selecionado no dicionário.
pub const DEFAULT_DICTIONARY_SHORTCUT: &str = "CommandOrControl+Alt+D";

/// Fontes de dados aceitas. Padrão: só fontes abertas (Wiktionary, WordNet,
/// Tatoeba, OPUS). Dicionários comerciais exigiriam licença paga.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataSourcePolicy {
    OpenOnly,
    AllowLicensed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcuts {
    pub translate: String,
    pub dictionary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub shortcuts: Shortcuts,
    /// Idioma de destino das traduções.
    pub target_language: Language,
    /// Pacotes de dicionário que o app procura na pasta de dados.
    pub packs: Vec<DictionaryPack>,
    pub data_sources: DataSourcePolicy,
    /// Iniciar junto com o sistema (ativado na fase 1).
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            shortcuts: Shortcuts {
                translate: DEFAULT_TRANSLATE_SHORTCUT.to_string(),
                dictionary: DEFAULT_DICTIONARY_SHORTCUT.to_string(),
            },
            target_language: Language::Pt,
            packs: DictionaryPack::DEFAULT.to_vec(),
            data_sources: DataSourcePolicy::OpenOnly,
            autostart: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcuts_are_distinct() {
        let s = Settings::default();
        assert_ne!(s.shortcuts.translate, s.shortcuts.dictionary);
    }

    #[test]
    fn defaults_cover_the_v01_scope() {
        let s = Settings::default();
        assert_eq!(s.target_language, Language::Pt);
        assert_eq!(s.packs.len(), 3);
        assert_eq!(s.data_sources, DataSourcePolicy::OpenOnly);
    }

    #[test]
    fn settings_round_trip_as_json() {
        let s = Settings::default();
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("\"target_language\":\"pt\""));
        assert!(json.contains("\"data_sources\":\"open_only\""));
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
    }
}
