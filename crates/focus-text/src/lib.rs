//! Leitura do campo de texto em foco, para o corretor que acompanha a
//! digitação em qualquer app (fase 8B).
//!
//! Regras de segurança, todas aplicadas aqui, antes de o texto sair desta
//! crate:
//!
//! - não é um registro de teclas: o texto vem da acessibilidade do sistema
//!   (AT-SPI), que diz qual campo está em foco e o que está escrito nele.
//!   Nada é gravado no disco;
//! - campos de senha ([`Skip::Password`]) e campos cujo nome indica cartão,
//!   código de verificação ou senha ([`Skip::Sensitive`]) não têm o texto
//!   lido, nem por um instante;
//! - apps da lista de excluídos ([`Policy::excluded_apps`]) e o próprio app
//!   são conferidos pelo nome do processo antes de qualquer leitura;
//! - só campos editáveis: a página de um site ou um documento somente
//!   leitura não são lidos ([`Skip::ReadOnly`], [`Skip::NotEditable`]).
//!
//! Os programas avisam quando o foco, o texto ou o cursor mudam ([`Signal`]),
//! então o leitor não precisa perguntar sem parar. [`Watcher`] decide quando
//! verificar: depois que o texto do campo para de mudar por um tempo
//! ([`Watcher::idle`]), e só se ele mudou desde a última verificação. Ele
//! guarda um hash do texto, não o texto.

mod atspi;
mod owner;
mod reader;
mod text;

pub use atspi::Node;
pub use reader::{Reader, Signal};

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use serde::Serialize;

/// Maior texto lido de um campo. Campos maiores (um documento
/// inteiro) ficam de fora por enquanto ([`Skip::TooLong`]).
pub const MAX_CHARS: usize = 10_000;

/// O que o leitor pode e não pode ler.
#[derive(Debug, Clone, Default)]
pub struct Policy {
    /// Processos que nunca são lidos ("keepassxc"), sem diferenciar
    /// maiúsculas.
    pub excluded_apps: Vec<String>,
    /// Processo do próprio app (as janelas dele não são corrigidas).
    pub own_pid: u32,
    pub max_chars: usize,
}

/// App dono do campo em foco.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppInfo {
    /// Nome do executável ("obsidian").
    pub process: String,
    pub pid: u32,
}

/// Retângulo em pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    fn same_line(&self, other: &Rect) -> bool {
        (self.top - other.top).abs() < self.height.max(other.height) / 2
    }

    /// O menor retângulo que cobre os dois.
    fn union(&self, other: &Rect) -> Rect {
        let (left, top) = (self.left.min(other.left), self.top.min(other.top));
        Rect {
            left,
            top,
            width: (self.left + self.width).max(other.left + other.width) - left,
            height: (self.top + self.height).max(other.top + other.height) - top,
        }
    }

    /// Está à vista dentro de `field`: na vertical, pelo menos a metade (a
    /// linha cortada no topo do campo não conta).
    fn visible_in(&self, field: &Rect) -> bool {
        let top = self.top.max(field.top);
        let bottom = (self.top + self.height).min(field.top + field.height);
        self.left + self.width > field.left
            && self.left < field.left + field.width
            && (bottom - top) * 2 >= self.height
    }

    /// Passa para o canto da janela que o Hyprland desenha, com `width` por
    /// `height` pixels lógicos. `frame` é a janela como o programa a informa:
    /// ela pode vir em pixels reais (com a escala do monitor) e incluir uma
    /// borda invisível em volta (10 px de cada lado no Chromium), igual dos
    /// dois lados.
    fn in_window(self, frame: &Rect, width: i32, height: i32) -> Rect {
        if width <= 0 || height <= 0 || frame.is_empty() {
            return Rect {
                left: self.left - frame.left,
                top: self.top - frame.top,
                ..self
            };
        }
        let scale = window_scale(frame, width, height);
        let to_logical = |n: i32| f64::from(n) / scale;
        let border = |theirs: i32, ours: i32| (to_logical(theirs) - f64::from(ours)).max(0.0) / 2.0;
        let round = |n: f64| n.round() as i32;
        Rect {
            left: round(to_logical(self.left - frame.left) - border(frame.width, width)),
            top: round(to_logical(self.top - frame.top) - border(frame.height, height)),
            width: round(to_logical(self.width)),
            height: round(to_logical(self.height)),
        }
    }
}

/// Escala em que o programa conta os pixels, pelo tamanho da janela. Com uma
/// borda invisível os dois lados sobram o mesmo tanto; com escala, sobram na
/// proporção do tamanho.
fn window_scale(frame: &Rect, width: i32, height: i32) -> f64 {
    const MAX_BORDER: i32 = 64;
    let (extra_w, extra_h) = (frame.width - width, frame.height - height);
    if extra_w <= MAX_BORDER && extra_h <= MAX_BORDER {
        return 1.0;
    }
    // frame = escala * (tamanho + borda), com a mesma borda nos dois eixos.
    if (width - height).abs() > 50 {
        let scale = f64::from(frame.width - frame.height) / f64::from(width - height);
        if (1.0..=4.0).contains(&scale) {
            return scale;
        }
    }
    (f64::from(frame.width) / f64::from(width)).clamp(1.0, 4.0)
}

/// Onde estão os trechos pedidos, em pixels lógicos contados do canto da
/// janela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// Endereço da janela no Hyprland e a posição dela na tela.
    pub window: Option<String>,
    pub window_at: Option<(i32, i32)>,
    pub window_size: Option<(i32, i32)>,
    pub field: Rect,
    /// O programa informou a posição de algum trecho (mesmo fora da vista).
    pub positions: bool,
    /// Um retângulo por linha de cada trecho.
    pub rects: Vec<Vec<Rect>>,
    /// Até onde vai o texto num campo baixo, mesmo fora da vista. `None` num
    /// campo alto ou se o programa não informa.
    pub text: Option<Rect>,
    /// Barra de endereço do Chromium: ela não informa a posição das palavras,
    /// só a do campo, que começa junto com o texto.
    pub address_bar: bool,
}

/// Campo editável em foco, com o texto. O texto só existe em memória.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub app: AppInfo,
    /// Identifica o campo enquanto ele existe (para saber se o foco mudou).
    pub key: FieldKey,
    /// Tipo de controle, para o painel ("campo", "documento").
    pub control: &'static str,
    pub text: String,
    /// É o endereço de uma página, na barra do navegador: não há o que corrigir.
    pub is_address: bool,
}

/// Um endereço ("github.com/x", "about:blank"), e não uma pesquisa escrita.
pub(crate) fn looks_like_address(text: &str) -> bool {
    let text = text.trim();
    !text.contains(char::is_whitespace) && text.contains(['.', '/', ':'])
}

/// Identidade de um campo: processo e objeto de acessibilidade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FieldKey {
    pub pid: u32,
    pub object: u64,
}

/// Por que o campo em foco não foi lido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Skip {
    /// Campo de senha.
    Password,
    /// Nome ou id do campo indica cartão, CVV, código, PIN ou senha.
    Sensitive,
    /// App na lista de excluídos.
    ExcludedApp,
    /// Terminal: o que se digita ali são comandos e senhas.
    Terminal,
    /// O próprio Dicionário.
    OwnApp,
    /// Campo somente leitura (a página de um site, um documento aberto
    /// para leitura).
    ReadOnly,
    /// O elemento em foco não é um campo de texto (um botão, uma lista).
    NotEditable,
    /// É um campo de texto, mas o app não expõe o conteúdo ao sistema
    /// (alguns apps em Electron, jogos).
    NoText,
    /// Texto maior que [`Policy::max_chars`].
    TooLong,
}

impl Skip {
    /// Explicação para o modo de teste.
    pub fn describe(self) -> &'static str {
        match self {
            Skip::Password => "campo de senha: não é lido",
            Skip::Sensitive => "campo de cartão, código ou senha: não é lido",
            Skip::ExcludedApp => "app na lista de excluídos",
            Skip::Terminal => "terminal: não é lido",
            Skip::OwnApp => "janela do próprio Dicionário",
            Skip::ReadOnly => "texto somente leitura (não é um campo de digitação)",
            Skip::NotEditable => "o foco não está num campo de texto",
            Skip::NoText => "este app não expõe o texto à acessibilidade",
            Skip::TooLong => "texto grande demais",
        }
    }
}

/// Resultado de uma leitura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
    /// Nada em foco (área de trabalho vazia).
    Nothing,
    Field(Field),
    Skipped {
        app: Option<AppInfo>,
        reason: Skip,
    },
}

/// Nome do processo sem caminho e em minúsculas. O ".exe" também sai: a lista
/// de excluídos importada da versão antiga do app tem nomes assim, e eles
/// precisam continuar valendo.
pub fn process_key(name: &str) -> String {
    let base = name.rsplit('/').next().unwrap_or(name).trim();
    let lower = base.to_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

/// O processo está na lista de excluídos.
pub fn is_excluded(process: &str, excluded: &[String]) -> bool {
    let key = process_key(process);
    !key.is_empty() && excluded.iter().any(|e| process_key(e) == key)
}

/// Algum nome do programa está na lista de excluídos: o nome inteiro ou uma
/// das partes dele ("com.bitwarden.desktop").
pub fn is_excluded_owner(names: &[String], excluded: &[String]) -> bool {
    names.iter().any(|name| {
        is_excluded(name, excluded) || name_parts(name).any(|part| is_excluded(part, excluded))
    })
}

fn name_parts(name: &str) -> impl Iterator<Item = &str> {
    name.split(|c: char| !c.is_alphanumeric() && c != '-')
}

/// Terminais, nunca lidos.
const TERMINALS: &[&str] = &[
    "alacritty",
    "blackbox",
    "foot",
    "footclient",
    "ghostty",
    "gnome-terminal",
    "gnome-terminal-server",
    "kgx",
    "kitty",
    "konsole",
    "ptyxis",
    "rio",
    "st",
    "tabby",
    "terminator",
    "tilix",
    "urxvt",
    "warp-terminal",
    "wezterm",
    "wezterm-gui",
    "xfce4-terminal",
    "xterm",
];

fn is_terminal(names: &[String]) -> bool {
    names.iter().any(|name| {
        let name = process_key(name);
        TERMINALS.contains(&name.as_str())
            || name
                .rsplit('.')
                .next()
                .is_some_and(|last| TERMINALS.contains(&last))
    })
}

/// Apps excluídos por padrão: gerenciadores de senhas.
pub const DEFAULT_EXCLUDED_APPS: &[&str] = &[
    "1password",
    "bitwarden",
    "bitwarden-desktop",
    "enpass",
    "keepass",
    "keepassxc",
    "lastpass",
    "proton-pass",
    "seahorse",
];

/// Pedaços de nome ou id de campo que indicam dado sensível. Comparados sem
/// acento e em minúsculas, dentro do texto todo ("cc-number", "Número do
/// cartão", "verification code").
const SENSITIVE_HINTS: &[&str] = &[
    "password",
    "passwd",
    "senha",
    "contrasena",
    "passcode",
    "pin",
    "cvv",
    "cvc",
    "csc",
    "card number",
    "cardnumber",
    "card-number",
    "cc-number",
    "ccnumber",
    "cc-csc",
    "cc-exp",
    "credit card",
    "cartao",
    "tarjeta",
    "security code",
    "codigo de seguranca",
    "verification code",
    "codigo de verificacao",
    "one-time",
    "one time code",
    "otp",
    "2fa",
    "token",
    "iban",
    "cpf",
    "ssn",
    "social security",
];

fn fold_ascii(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// O nome, o id ou a dica do campo indicam senha, cartão ou código. Palavras
/// curtas ("pin", "otp", "cpf") só contam inteiras, para "spinner" ou
/// "Opinião" não caírem aqui.
pub fn is_sensitive_name(labels: &[&str]) -> bool {
    labels.iter().any(|label| {
        let text = fold_ascii(&label.to_lowercase());
        SENSITIVE_HINTS.iter().any(|hint| {
            if hint.len() > 4 {
                text.contains(hint)
            } else {
                text.split(|c: char| !c.is_alphanumeric())
                    .any(|w| w == *hint)
            }
        })
    })
}

/// Hash do texto (para o [`Watcher`] saber se mudou sem guardar o texto).
pub fn text_hash(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// Decide quando verificar o campo em foco: quando o texto fica parado por
/// [`Watcher::idle`] depois de mudar, uma vez por versão do texto.
#[derive(Debug, Clone)]
pub struct Watcher {
    pub idle: Duration,
    /// Campo e texto da última leitura, e desde quando estão assim.
    current: Option<(FieldKey, u64, Instant)>,
    /// Campo e texto da última verificação.
    checked: Option<(FieldKey, u64)>,
    /// Último aviso de mudança que ainda não foi lido.
    touched: Option<Instant>,
}

impl Watcher {
    pub fn new(idle: Duration) -> Watcher {
        Watcher {
            idle,
            current: None,
            checked: None,
            touched: None,
        }
    }

    /// O programa avisou que o texto do campo mudou: a espera recomeça.
    pub fn touch(&mut self, now: Instant) {
        self.touched = Some(now);
    }

    /// Algo mudou no programa, talvez não no campo: lê daqui a pouco, sem
    /// adiar uma espera que já começou (uma conversa movimentada adiaria para
    /// sempre).
    pub fn nudge(&mut self, now: Instant) {
        self.touched.get_or_insert(now);
    }

    /// Quando ler de novo, se há algo a esperar.
    pub fn due_at(&self) -> Option<Instant> {
        let pending = self
            .current
            .filter(|(key, hash, _)| self.checked != Some((*key, *hash)))
            .map(|(_, _, since)| since);
        self.touched.or(pending).map(|t| t + self.idle)
    }

    /// Registra uma leitura. Devolve `true` quando é hora de verificar.
    pub fn observe(&mut self, key: FieldKey, hash: u64, now: Instant) -> bool {
        let touched = self.touched.take();
        match self.current {
            Some((k, h, since)) if k == key && h == hash => {
                if now.duration_since(since) >= self.idle && self.checked != Some((key, hash)) {
                    self.checked = Some((key, hash));
                    return true;
                }
                false
            }
            current => {
                // Com o aviso da mudança, a espera conta dele, e não desta
                // leitura. Num campo novo, conta daqui.
                let same_field = current.is_some_and(|(k, _, _)| k == key);
                let since = touched.filter(|_| same_field).unwrap_or(now);
                self.current = Some((key, hash, since));
                if now.duration_since(since) >= self.idle && self.checked != Some((key, hash)) {
                    self.checked = Some((key, hash));
                    return true;
                }
                false
            }
        }
    }

    /// O foco saiu de um campo de texto: a próxima volta a ele conta como
    /// mudança (e o texto é verificado de novo se tiver mudado).
    pub fn forget(&mut self) {
        self.current = None;
        self.touched = None;
    }

    /// Esquece também a última verificação (ao mudar as configurações).
    pub fn reset(&mut self) {
        self.current = None;
        self.touched = None;
        self.checked = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_names_compare_without_path_or_case() {
        assert_eq!(process_key("/usr/bin/KeePassXC"), "keepassxc");
        assert_eq!(process_key("brave"), "brave");
        // Lista vinda da versão antiga, com ".exe".
        let list = vec!["KeePassXC.exe".to_string(), "banco".to_string()];
        assert!(is_excluded("keepassxc", &list));
        assert!(is_excluded("/opt/banco/Banco", &list));
        assert!(!is_excluded("brave", &list));
        assert!(!is_excluded("", &list));
    }

    #[test]
    fn sensitive_field_names() {
        for label in [
            "Password",
            "Senha",
            "Número do cartão",
            "cc-number",
            "CVV",
            "Código de segurança",
            "Enter the verification code",
            "PIN",
            "otp-input",
            "CPF",
        ] {
            assert!(is_sensitive_name(&[label]), "{label}");
        }
        for label in [
            "Mensagem",
            "Type a message",
            "Opinião",
            "spinner",
            "Search",
            "Pinterest",
            "",
        ] {
            assert!(!is_sensitive_name(&[label]), "{label}");
        }
        assert!(is_sensitive_name(&["Mensagem", "txtSenha"]));
    }

    #[test]
    fn skip_reasons_serialize_in_snake_case() {
        assert_eq!(
            serde_json::to_string(&Skip::ExcludedApp).unwrap(),
            r#""excluded_app""#
        );
        assert!(!Skip::NoText.describe().is_empty());
    }

    #[test]
    fn watcher_checks_after_the_text_stops_changing() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let key = FieldKey { pid: 1, object: 2 };
        let mut w = Watcher::new(Duration::from_millis(1000));
        assert!(!w.observe(key, 10, ms(0)));
        assert!(!w.observe(key, 11, ms(400))); // ainda digitando
        assert!(!w.observe(key, 11, ms(1000)));
        assert!(w.observe(key, 11, ms(1400))); // parado por 1 s
        assert!(!w.observe(key, 11, ms(3000))); // já verificado
        // Outro campo com o mesmo texto conta como novo.
        let other = FieldKey { object: 9, ..key };
        assert!(!w.observe(other, 11, ms(3100)));
        assert!(w.observe(other, 11, ms(4200)));
        // Sai e volta ao mesmo campo sem mudar nada: não verifica de novo...
        w.forget();
        assert!(!w.observe(other, 11, ms(5000)));
        assert!(!w.observe(other, 11, ms(6500)));
        // ...a não ser que as configurações mudem.
        w.reset();
        assert!(!w.observe(other, 11, ms(7000)));
        assert!(w.observe(other, 11, ms(8000)));
        // Outro campo verificado antes volta a ser verificado (os erros dele
        // precisam aparecer de novo).
        assert!(!w.observe(key, 11, ms(8100)));
        assert!(w.observe(key, 11, ms(9200)));
    }

    #[test]
    fn watcher_waits_from_the_last_change_notice() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let key = FieldKey { pid: 1, object: 2 };
        let mut w = Watcher::new(Duration::from_millis(500));
        assert_eq!(w.due_at(), None);
        assert!(!w.observe(key, 1, ms(0)));
        assert_eq!(w.due_at(), Some(ms(500)));
        assert!(w.observe(key, 1, ms(500)));
        assert_eq!(w.due_at(), None);
        // Digitando: cada aviso adia a leitura, e uma só basta no fim.
        w.touch(ms(1000));
        w.touch(ms(1300));
        assert_eq!(w.due_at(), Some(ms(1800)));
        assert!(w.observe(key, 2, ms(1800)));
        assert_eq!(w.due_at(), None);
        // Avisos de outra parte do programa não adiam para sempre.
        w.nudge(ms(2000));
        w.nudge(ms(2400));
        assert_eq!(w.due_at(), Some(ms(2500)));
        assert!(!w.observe(key, 2, ms(2500)));
        assert_eq!(w.due_at(), None);
    }

    #[test]
    fn every_name_of_the_app_counts() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let excluded: Vec<String> = DEFAULT_EXCLUDED_APPS
            .iter()
            .map(|s| s.to_string())
            .collect();
        for app in [
            names(&["electron", "bitwarden"]),
            names(&["bwrap", "com.bitwarden.desktop"]),
            names(&["KeePassXC"]),
        ] {
            assert!(is_excluded_owner(&app, &excluded), "{app:?}");
        }
        assert!(!is_excluded_owner(
            &names(&["brave", "Brave Browser"]),
            &excluded
        ));
        for t in [
            "kitty",
            "org.wezfurlong.wezterm",
            "/usr/bin/foot",
            "Alacritty",
        ] {
            assert!(is_terminal(&names(&[t])), "{t}");
        }
        for t in ["footnote", "gnome-text-editor", "obsidian", "claude"] {
            assert!(!is_terminal(&names(&[t])), "{t}");
        }
    }

    fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect {
            left,
            top,
            width,
            height,
        }
    }

    #[test]
    fn invisible_border_is_discounted() {
        // Medido no Chromium 159: janela de 1020x636 informada com 1040x656.
        let word = rect(110, 210, 40, 18);
        assert_eq!(
            word.in_window(&rect(0, 0, 1040, 656), 1020, 636),
            rect(100, 200, 40, 18)
        );
        assert_eq!(
            word.in_window(&rect(5, 7, 1040, 656), 1040, 656),
            rect(105, 203, 40, 18)
        );
        // Sem saber o tamanho no Hyprland.
        assert_eq!(
            word.in_window(&rect(5, 7, 1040, 656), 0, 0),
            rect(105, 203, 40, 18)
        );
    }

    #[test]
    fn real_pixels_become_logical() {
        // Escala 1,5 com a borda de 10 px lógicos: 1.5 * (1020 + 20).
        let frame = rect(0, 0, 1560, 984);
        assert_eq!(
            rect(165, 315, 60, 27).in_window(&frame, 1020, 636),
            rect(100, 200, 40, 18)
        );
    }

    #[test]
    fn half_hidden_lines_are_out() {
        let field = rect(10, 100, 300, 60);
        assert!(rect(20, 100, 40, 18).visible_in(&field));
        assert!(rect(20, 92, 40, 18).visible_in(&field));
        assert!(!rect(20, 88, 40, 18).visible_in(&field));
        assert!(!rect(320, 110, 40, 18).visible_in(&field));
    }

    #[test]
    fn hash_changes_with_the_text() {
        assert_eq!(text_hash("oi"), text_hash("oi"));
        assert_ne!(text_hash("oi"), text_hash("oi!"));
    }

    #[test]
    fn addresses_are_not_searches() {
        for address in ["github.com/x", "about:blank", " localhost:1420 "] {
            assert!(looks_like_address(address), "{address}");
        }
        for search in ["tezte", "eu fasso um tezte", "o que é github.com", ""] {
            assert!(!looks_like_address(search), "{search}");
        }
    }
}
