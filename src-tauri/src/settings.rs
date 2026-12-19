//! Configurações do app: padrões e arquivo `settings.json`.
//!
//! Tudo que é "decisão padrão fácil de mudar" fica aqui, num lugar só.
//! O arquivo fica na pasta de configuração do app
//! (`%APPDATA%\io.github.user873ugf.dicionario` no Windows). Campos que
//! faltarem no arquivo voltam ao padrão.

use std::fs;
use std::path::Path;

use dict_core::{DictionaryPack, Language};
use serde::{Deserialize, Serialize};

/// Nome do arquivo dentro da pasta de configuração do app.
pub const FILE_NAME: &str = "settings.json";

/// Atalho de traduzir o texto selecionado (formato de acelerador do Tauri).
/// `CommandOrControl` vira Ctrl no Windows/Linux e Cmd no macOS.
pub const DEFAULT_TRANSLATE_SHORTCUT: &str = "CommandOrControl+Alt+T";

/// Atalho de abrir o texto selecionado no dicionário.
pub const DEFAULT_DICTIONARY_SHORTCUT: &str = "CommandOrControl+Alt+D";

/// Atalho de corrigir o texto selecionado (corretor, função 3).
pub const DEFAULT_CHECK_SHORTCUT: &str = "CommandOrControl+Alt+G";

/// Fontes de dados aceitas. Padrão: só fontes abertas (Wiktionary, WordNet,
/// Tatoeba, OPUS). Dicionários comerciais exigiriam licença paga.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataSourcePolicy {
    OpenOnly,
    AllowLicensed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcuts {
    pub translate: String,
    pub dictionary: String,
    pub check: String,
}

/// Opções do corretor de texto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GrammarSettings {
    /// Abrir o servidor do LanguageTool junto com o app (senão, só no
    /// primeiro uso, que então demora alguns segundos a mais).
    pub start_with_app: bool,
    /// Modo rigoroso: mais regras de estilo e tipografia.
    pub picky: bool,
    /// Variante usada quando o texto é detectado como português.
    pub portuguese_variant: String,
    /// Variante usada quando o texto é detectado como inglês.
    pub english_variant: String,
    /// Idiomas em que o usuário escreve ("pt", "en", "es", "fr", "de",
    /// "it"). O corretor detecta o idioma de cada frase entre estes, e uma
    /// palavra de um deles no meio de outro ("deploy" num texto em
    /// português) não é marcada se estiver no dicionário.
    pub languages: Vec<String>,
}

impl GrammarSettings {
    /// Idiomas ligados que o detector conhece (sem repetir); nenhum vira
    /// português e inglês.
    pub fn detect_languages(&self) -> Vec<lang_detect::Lang> {
        let mut out: Vec<lang_detect::Lang> = Vec::new();
        for code in &self.languages {
            if let Some(lang) = lang_detect::Lang::from_code(code)
                && !out.contains(&lang)
            {
                out.push(lang);
            }
        }
        if out.is_empty() {
            out = lang_detect::Lang::DEFAULT.to_vec();
        }
        out
    }

    /// Variante do LanguageTool para um idioma ("pt" → "pt-BR").
    pub fn variant(&self, lang: lang_detect::Lang) -> String {
        use lang_detect::Lang;
        match lang {
            Lang::Pt => self.portuguese_variant.clone(),
            Lang::En => self.english_variant.clone(),
            Lang::De => "de-DE".into(),
            Lang::Es | Lang::Fr | Lang::It => lang.code().into(),
        }
    }
}

impl Default for GrammarSettings {
    fn default() -> Self {
        GrammarSettings {
            start_with_app: true,
            picky: false,
            portuguese_variant: "pt-BR".into(),
            english_variant: "en-US".into(),
            languages: vec!["pt".into(), "en".into()],
        }
    }
}

/// Corretor no PC inteiro (fase 8B): lê o campo em que o usuário está
/// digitando, em qualquer app, e verifica o texto quando ele para de digitar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorSettings {
    /// Desligado por padrão: o usuário liga nas Configurações.
    pub enabled: bool,
    /// Apps que nunca são lidos (nome do executável).
    pub excluded_apps: Vec<String>,
    /// Quanto tempo o texto precisa ficar parado para ser verificado (ms).
    pub idle_ms: u64,
}

impl Default for MonitorSettings {
    fn default() -> Self {
        MonitorSettings {
            enabled: false,
            excluded_apps: focus_text::DEFAULT_EXCLUDED_APPS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            idle_ms: 1500,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub shortcuts: Shortcuts,
    /// Idioma de destino das traduções.
    pub target_language: Language,
    /// Pacotes de dicionário que o app procura na pasta de dados.
    pub packs: Vec<DictionaryPack>,
    pub data_sources: DataSourcePolicy,
    /// Iniciar junto com o sistema.
    pub autostart: bool,
    /// Guardar as consultas no histórico.
    pub save_history: bool,
    pub grammar: GrammarSettings,
    /// Corretor no PC inteiro.
    pub monitor: MonitorSettings,
    /// Servidor MCP (Claude Desktop e outros assistentes): desligado,
    /// somente leitura ou leitura e escrita.
    pub mcp: mcp_core::Access,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Shortcuts {
            translate: DEFAULT_TRANSLATE_SHORTCUT.to_string(),
            dictionary: DEFAULT_DICTIONARY_SHORTCUT.to_string(),
            check: DEFAULT_CHECK_SHORTCUT.to_string(),
        }
    }
}

impl Settings {
    /// Lê o arquivo; se não existir ou estiver corrompido, usa os padrões.
    pub fn load(path: &Path) -> Settings {
        fs::read_to_string(path)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    /// Grava o arquivo, criando a pasta se preciso. Escreve num arquivo
    /// temporário e renomeia, para não deixar um JSON pela metade.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            shortcuts: Shortcuts::default(),
            target_language: Language::Pt,
            packs: DictionaryPack::DEFAULT.to_vec(),
            data_sources: DataSourcePolicy::OpenOnly,
            autostart: true,
            save_history: true,
            grammar: GrammarSettings::default(),
            monitor: MonitorSettings::default(),
            mcp: mcp_core::Access::Off,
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
        assert_ne!(s.shortcuts.check, s.shortcuts.translate);
        assert_ne!(s.shortcuts.check, s.shortcuts.dictionary);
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

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let s: Settings =
            serde_json::from_str(r#"{"shortcuts":{"translate":"Alt+F1"},"autostart":false}"#)
                .unwrap();
        assert_eq!(s.shortcuts.translate, "Alt+F1");
        assert_eq!(s.shortcuts.dictionary, DEFAULT_DICTIONARY_SHORTCUT);
        assert!(!s.autostart);
        assert!(s.save_history);
        assert_eq!(s.target_language, Language::Pt);
        // Arquivos de versões anteriores ganham o atalho e as opções do corretor.
        assert_eq!(s.shortcuts.check, DEFAULT_CHECK_SHORTCUT);
        assert_eq!(s.grammar, GrammarSettings::default());
        // O corretor no PC inteiro e o MCP começam desligados.
        assert!(!s.monitor.enabled);
        assert!(s.monitor.excluded_apps.iter().any(|a| a == "KeePass.exe"));
        assert_eq!(s.mcp, mcp_core::Access::Off);
    }

    #[test]
    fn grammar_languages_are_parsed_and_default_to_pt_en() {
        use lang_detect::Lang;
        let mut g = GrammarSettings::default();
        assert_eq!(g.detect_languages(), [Lang::Pt, Lang::En]);
        g.languages = vec!["en".into(), "xx".into(), "EN".into(), "es".into()];
        assert_eq!(g.detect_languages(), [Lang::En, Lang::Es]);
        g.languages.clear();
        assert_eq!(g.detect_languages(), [Lang::Pt, Lang::En]);
        assert_eq!(g.variant(Lang::Pt), "pt-BR");
        assert_eq!(g.variant(Lang::De), "de-DE");
        assert_eq!(g.variant(Lang::Fr), "fr");
        // Arquivos antigos, sem a lista, ficam com português e inglês.
        let old: GrammarSettings = serde_json::from_str(r#"{"picky":true}"#).unwrap();
        assert_eq!(old.languages, ["pt", "en"]);
    }

    #[test]
    fn mcp_access_round_trips() {
        let s: Settings = serde_json::from_str(r#"{"mcp":"read_write"}"#).unwrap();
        assert_eq!(s.mcp, mcp_core::Access::ReadWrite);
        assert!(
            serde_json::to_string(&s)
                .unwrap()
                .contains(r#""mcp":"read_write""#)
        );
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("dicionario-test-{}", std::process::id()));
        let path = dir.join("sub").join(FILE_NAME);
        let mut s = Settings::default();
        s.shortcuts.translate = "Ctrl+Shift+F9".into();
        s.autostart = false;
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        fs::write(&path, "{ quebrado").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        assert_eq!(
            Settings::load(&dir.join("nao-existe.json")),
            Settings::default()
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
