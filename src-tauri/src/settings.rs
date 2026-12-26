//! Configurações do app: padrões e arquivo `settings.json`.
//!
//! Tudo que é "decisão padrão fácil de mudar" fica aqui, num lugar só.
//! O arquivo fica na pasta de configuração do app
//! (`~/.config/io.github.user873ugf.dicionario`). Campos que
//! faltarem no arquivo voltam ao padrão.

use std::fs;
use std::path::Path;

use dict_core::{DictionaryPack, Language};
use serde::{Deserialize, Serialize};

/// Nome do arquivo dentro da pasta de configuração do app.
pub const FILE_NAME: &str = "settings.json";

/// Atalho de traduzir o texto selecionado (formato de acelerador do Tauri).
/// `CommandOrControl` é o Ctrl.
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

/// Traço da linha sob o erro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    Wavy,
    Straight,
    Dotted,
    Dashed,
    Double,
    /// Sem linha (só o fundo).
    None,
}

/// Aparência das marcas de um tipo de erro no corretor do PC inteiro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkStyle {
    /// Mostrar este tipo de erro na tela.
    pub visible: bool,
    /// Cor em `#rrggbb`.
    pub color: String,
    pub line: LineStyle,
    /// Espessura da linha em pixels (1 a 6).
    pub thickness: u8,
    /// Opacidade da linha, de 0 a 100.
    pub line_opacity: u8,
    /// Fundo colorido atrás da palavra, como um marca-texto.
    pub background: bool,
    /// Opacidade do fundo, de 0 a 100.
    pub background_opacity: u8,
}

impl MarkStyle {
    fn with_color(color: &str) -> MarkStyle {
        MarkStyle {
            color: color.into(),
            ..MarkStyle::default()
        }
    }

    /// Valores fora da faixa voltam para dentro (arquivo editado à mão).
    pub fn clamped(mut self) -> MarkStyle {
        self.thickness = self.thickness.clamp(1, 6);
        self.line_opacity = self.line_opacity.min(100);
        self.background_opacity = self.background_opacity.min(100);
        self.color = valid_color(self.color);
        self
    }
}

/// Cor de um arquivo editado à mão: a que não for `#rrggbb` vira a padrão.
fn valid_color(color: String) -> String {
    let hex = color.trim_start_matches('#');
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        color
    } else {
        "#e53935".into()
    }
}

impl Default for MarkStyle {
    /// Linha reta e grossa com um fundo leve: diferente da onda vermelha
    /// dos corretores do navegador e dos outros programas.
    fn default() -> Self {
        MarkStyle {
            visible: true,
            color: "#e53935".into(),
            line: LineStyle::Straight,
            thickness: 3,
            line_opacity: 90,
            background: true,
            background_opacity: 15,
        }
    }
}

/// Aparência de cada tipo de erro (as mesmas cores da aba Corrigir).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnderlineStyles {
    pub spelling: MarkStyle,
    pub grammar: MarkStyle,
    pub punctuation: MarkStyle,
    pub typography: MarkStyle,
    pub confused_words: MarkStyle,
    pub style: MarkStyle,
    pub other: MarkStyle,
}

impl Default for UnderlineStyles {
    fn default() -> Self {
        UnderlineStyles {
            spelling: MarkStyle::with_color("#e53935"),
            grammar: MarkStyle::with_color("#ef8f00"),
            punctuation: MarkStyle::with_color("#8e24aa"),
            typography: MarkStyle::with_color("#00897b"),
            confused_words: MarkStyle::with_color("#d81b60"),
            style: MarkStyle::with_color("#1e88e5"),
            other: MarkStyle::with_color("#757575"),
        }
    }
}

impl UnderlineStyles {
    pub fn clamped(self) -> UnderlineStyles {
        UnderlineStyles {
            spelling: self.spelling.clamped(),
            grammar: self.grammar.clamped(),
            punctuation: self.punctuation.clamped(),
            typography: self.typography.clamped(),
            confused_words: self.confused_words.clamped(),
            style: self.style.clamped(),
            other: self.other.clamped(),
        }
    }

    pub fn get(&self, category: grammar_core::Category) -> &MarkStyle {
        use grammar_core::Category as C;
        match category {
            C::Spelling => &self.spelling,
            C::Grammar => &self.grammar,
            C::Punctuation => &self.punctuation,
            C::Typography => &self.typography,
            C::ConfusedWords => &self.confused_words,
            C::Style => &self.style,
            C::Other => &self.other,
        }
    }
}

/// Fundo do selo "N erros".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeFill {
    /// Claro, com um tom da cor.
    Tinted,
    /// A própria cor.
    Solid,
    /// Escuro.
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeShape {
    Pill,
    Rounded,
    Square,
}

/// O que aparece dentro do selo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeContent {
    /// "3 erros".
    Full,
    Number,
    /// Só a bolinha.
    Dot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgePosition {
    /// Dentro do campo, no canto direito; se o texto chega lá, acima dele.
    Auto,
    Inside,
    Above,
    Below,
    Beside,
}

/// Aparência do selo "N erros" do corretor no PC inteiro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BadgeStyle {
    pub visible: bool,
    /// Usar a cor do tipo do primeiro erro, em vez de `color`.
    pub auto_color: bool,
    /// Cor em `#rrggbb`.
    pub color: String,
    pub fill: BadgeFill,
    pub border: bool,
    /// Opacidade do selo todo, de 20 a 100.
    pub opacity: u8,
    /// Altura em pixels (18 a 40).
    pub size: u8,
    pub shape: BadgeShape,
    pub content: BadgeContent,
    pub position: BadgePosition,
}

impl Default for BadgeStyle {
    fn default() -> Self {
        BadgeStyle {
            visible: true,
            auto_color: true,
            color: "#e53935".into(),
            fill: BadgeFill::Tinted,
            border: true,
            opacity: 100,
            size: 28,
            shape: BadgeShape::Pill,
            content: BadgeContent::Full,
            position: BadgePosition::Auto,
        }
    }
}

impl BadgeStyle {
    /// Valores fora da faixa voltam para dentro (arquivo editado à mão).
    pub fn clamped(mut self) -> BadgeStyle {
        self.opacity = self.opacity.clamp(20, 100);
        self.size = self.size.clamp(18, 40);
        self.color = valid_color(self.color);
        self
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
    /// Aparência das marcas na tela, por tipo de erro.
    pub underline: UnderlineStyles,
    /// Aparência do selo "N erros".
    pub badge: BadgeStyle,
}

/// Pausa curta antes de verificar (tempo real: marca enquanto o usuário
/// escreve, entre uma palavra e outra).
pub const REALTIME_IDLE_MS: u64 = 500;
/// Padrão antigo (antes do tempo real), trocado ao ler as configurações.
const OLD_IDLE_MS: u64 = 1500;

impl Default for MonitorSettings {
    fn default() -> Self {
        MonitorSettings {
            enabled: false,
            excluded_apps: focus_text::DEFAULT_EXCLUDED_APPS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            idle_ms: REALTIME_IDLE_MS,
            underline: UnderlineStyles::default(),
            badge: BadgeStyle::default(),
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
        let mut s: Settings = fs::read_to_string(path)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        s.migrate();
        s
    }

    /// Ajustes de versões antigas do arquivo.
    fn migrate(&mut self) {
        // O padrão antigo esperava 1,5 s parado; o tempo real usa 0,5 s.
        if self.monitor.idle_ms == OLD_IDLE_MS {
            self.monitor.idle_ms = REALTIME_IDLE_MS;
        }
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
        assert!(s.monitor.excluded_apps.iter().any(|a| a == "keepassxc"));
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
    fn underline_styles_default_and_clamp() {
        let s = UnderlineStyles::default();
        assert_eq!(s.grammar.color, "#ef8f00");
        assert_eq!(s.spelling.line, LineStyle::Straight);
        assert!(s.spelling.background);
        assert_eq!(s.get(grammar_core::Category::Style).color, "#1e88e5");
        // Campos que faltam voltam ao padrão; valores absurdos voltam à faixa.
        let m: MonitorSettings = serde_json::from_str(
            r#"{"underline":{"spelling":{"color":"azul","thickness":40,"line":"wavy","background_opacity":250}}}"#,
        )
        .unwrap();
        let sp = m.underline.clone().clamped().spelling;
        assert_eq!(sp.color, "#e53935");
        assert_eq!(sp.thickness, 6);
        assert_eq!(sp.line, LineStyle::Wavy);
        assert_eq!(sp.background_opacity, 100);
        assert!(sp.visible);
        assert_eq!(m.underline.grammar, UnderlineStyles::default().grammar);
    }

    #[test]
    fn badge_style_defaults_and_clamps() {
        // Arquivos antigos, sem o selo, ficam com o padrão.
        let old: MonitorSettings = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert_eq!(old.badge, BadgeStyle::default());
        let m: MonitorSettings = serde_json::from_str(
            r#"{"badge":{"color":"azul","size":200,"opacity":0,"position":"above","content":"dot"}}"#,
        )
        .unwrap();
        let badge = m.badge.clamped();
        assert_eq!(badge.color, "#e53935");
        assert_eq!((badge.size, badge.opacity), (40, 20));
        assert_eq!(badge.position, BadgePosition::Above);
        assert_eq!(badge.content, BadgeContent::Dot);
        assert!(badge.visible && badge.auto_color);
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

    #[test]
    fn old_idle_default_becomes_realtime() {
        let mut s: Settings = serde_json::from_str(r#"{"monitor":{"idle_ms":1500}}"#).unwrap();
        s.migrate();
        assert_eq!(s.monitor.idle_ms, REALTIME_IDLE_MS);
        let mut s: Settings = serde_json::from_str(r#"{"monitor":{"idle_ms":3000}}"#).unwrap();
        s.migrate();
        assert_eq!(s.monitor.idle_ms, 3000);
    }
}
