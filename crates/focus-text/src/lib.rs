//! Leitura do campo de texto em foco, para o corretor que acompanha a
//! digitação em qualquer app (fase 8B).
//!
//! Regras de segurança, todas aplicadas aqui, antes de o texto sair desta
//! crate:
//!
//! - não é um registro de teclas: o app só pergunta ao sistema, de tempos em
//!   tempos, qual campo está em foco e o que está escrito nele (UI Automation
//!   no Windows). Nada é gravado no disco;
//! - campos de senha ([`Skip::Password`]) e campos cujo nome indica cartão,
//!   código de verificação ou senha ([`Skip::Sensitive`]) não têm o texto
//!   lido, nem por um instante;
//! - apps da lista de excluídos ([`Policy::excluded_apps`]) e o próprio app
//!   são conferidos pelo nome do processo antes de qualquer leitura;
//! - só campos editáveis: a página de um site ou um documento somente
//!   leitura não são lidos ([`Skip::ReadOnly`], [`Skip::NotEditable`]).
//!
//! [`Watcher`] decide quando verificar: depois que o texto do campo para de
//! mudar por um tempo ([`Watcher::idle`]), e só se ele mudou desde a última
//! verificação. Ele guarda um hash do texto, não o texto.

pub mod paint;

#[cfg(windows)]
mod layer;
#[cfg(windows)]
mod windows;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use serde::Serialize;

/// Maior texto lido de um campo. Campos maiores (um documento inteiro do
/// Word) ficam de fora por enquanto ([`Skip::TooLong`]).
pub const MAX_CHARS: usize = 10_000;

/// O que o leitor pode e não pode ler.
#[derive(Debug, Clone, Default)]
pub struct Policy {
    /// Processos que nunca são lidos ("keepass.exe"), sem diferenciar
    /// maiúsculas e com ou sem o ".exe".
    pub excluded_apps: Vec<String>,
    /// Processo do próprio app (as janelas dele não são corrigidas).
    pub own_pid: u32,
    pub max_chars: usize,
}

/// App dono do campo em foco.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppInfo {
    /// Nome do executável ("WhatsApp.exe").
    pub process: String,
    pub pid: u32,
}

/// Retângulo na tela, em pixels físicos.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Campo editável em foco, com o texto. O texto só existe em memória.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub app: AppInfo,
    /// Identifica o campo enquanto ele existe (para saber se o foco mudou).
    pub key: FieldKey,
    /// Tipo de controle, para o modo de teste ("Edit", "Document").
    pub control: &'static str,
    pub bounds: Rect,
    pub text: String,
}

/// Identidade de um campo: processo, janela e controle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FieldKey {
    pub pid: u32,
    pub window: isize,
    pub control: i32,
    pub runtime: u64,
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
    /// O próprio Dicionário.
    OwnApp,
    /// Campo somente leitura (a página de um site, um documento aberto
    /// para leitura).
    ReadOnly,
    /// O elemento em foco não é um campo de texto (um botão, uma lista).
    NotEditable,
    /// É um campo de texto, mas o app não expõe o conteúdo ao sistema
    /// (alguns apps em Electron, jogos, terminais).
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
            Skip::OwnApp => "janela do próprio Dicionário",
            Skip::ReadOnly => "texto somente leitura (não é um campo de digitação)",
            Skip::NotEditable => "o foco não está num campo de texto",
            Skip::NoText => "este app não expõe o texto ao Windows",
            Skip::TooLong => "texto grande demais",
        }
    }
}

/// Resultado de uma leitura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
    /// Nada em foco (área de trabalho, janela minimizada).
    Nothing,
    Field(Field),
    Skipped {
        app: Option<AppInfo>,
        reason: Skip,
    },
}

/// O sistema atual tem leitor do campo em foco.
pub fn supported() -> bool {
    cfg!(windows)
}

/// Leitor do campo em foco. Crie e use numa thread só (no Windows ele
/// segura a conexão COM com a UI Automation dessa thread).
pub struct Reader {
    #[cfg(windows)]
    inner: windows::Reader,
}

impl Reader {
    /// Em sistemas sem leitor, devolve `Err` com a explicação.
    pub fn new() -> Result<Reader, String> {
        #[cfg(windows)]
        {
            Ok(Reader {
                inner: windows::Reader::new()?,
            })
        }
        #[cfg(not(windows))]
        {
            Err("O corretor no PC inteiro só funciona no Windows por enquanto.".into())
        }
    }

    /// Lê o campo em foco seguindo a política. Bloqueante (até ~1 s com apps
    /// que não respondem): chame fora da thread da interface.
    pub fn read(&self, policy: &Policy) -> Result<Focus, String> {
        #[cfg(windows)]
        {
            self.inner.read(policy)
        }
        #[cfg(not(windows))]
        {
            let _ = policy;
            Err("sem leitor neste sistema".into())
        }
    }
}

/// Onde estão os erros na tela e onde está o cursor de texto, no campo em
/// foco (para o sublinhado e o balão da fase 8C).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Located {
    /// Retângulos de cada trecho pedido (um por linha que ele ocupa; vazio
    /// se o trecho está fora da área visível).
    pub rects: Vec<Vec<Rect>>,
    /// Posição do cursor de texto, em unidades UTF-16 desde o começo do
    /// texto (`None` com uma seleção de verdade ou se o app não diz).
    pub caret: Option<usize>,
}

impl Reader {
    /// Retângulos dos trechos `spans` (início e tamanho em UTF-16) e posição
    /// do cursor no campo `key`: o em foco ou, se o foco saiu, o último lido.
    /// Trechos cobertos por outra janela ficam de fora. `None` se o campo
    /// sumiu ou o app não dá as posições (campos só com ValuePattern).
    ///
    /// `text` é o texto verificado (para achar as palavras na leitura da
    /// tela); com `ocr`, quando o app não dá as posições, lê a imagem do
    /// próprio campo (só ela, só na memória) para achar onde cada palavra
    /// está.
    pub fn locate(
        &self,
        key: FieldKey,
        spans: &[(usize, usize)],
        text: &str,
        ocr: bool,
    ) -> Option<Located> {
        #[cfg(windows)]
        {
            self.inner.locate(key, spans, text, ocr)
        }
        #[cfg(not(windows))]
        {
            let _ = (key, spans, text, ocr);
            None
        }
    }
}

impl Reader {
    /// O último campo lido, depois que o foco saiu dele (o usuário clicou
    /// fora): hash do texto atual e retângulo na tela. `None` se ele sumiu,
    /// a janela foi minimizada, está coberta ou é outro campo.
    pub fn kept(&self, key: FieldKey) -> Option<(u64, Rect)> {
        #[cfg(windows)]
        {
            self.inner.kept(key)
        }
        #[cfg(not(windows))]
        {
            let _ = key;
            None
        }
    }
}

/// Camada das marcas: janela transparente desenhada direto pelo sistema,
/// que não recebe cliques nem foco e anda junto com a janela do app. Só no
/// Windows; nos outros sistemas [`MarkLayer::new`] devolve `None`.
pub struct MarkLayer {
    #[cfg(windows)]
    inner: layer::Layer,
}

impl MarkLayer {
    pub fn new() -> Option<MarkLayer> {
        #[cfg(windows)]
        {
            Some(MarkLayer {
                inner: layer::Layer::new()?,
            })
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    /// Desenha `marks` (retângulos relativos a `area`) sobre `area`, em
    /// pixels físicos da tela.
    pub fn show(&self, area: Rect, marks: Vec<paint::PaintMark>) {
        #[cfg(windows)]
        self.inner.show(area, marks);
        #[cfg(not(windows))]
        let _ = (area, marks);
    }

    pub fn hide(&self) {
        #[cfg(windows)]
        self.inner.hide();
    }

    /// Segue a janela `window` do app: quando ela anda, a camada e as
    /// `companions` (o selo) andam junto na hora.
    pub fn follow(&self, window: isize, companions: Vec<isize>) {
        #[cfg(windows)]
        self.inner.follow(window, companions);
        #[cfg(not(windows))]
        let _ = (window, companions);
    }
}

impl Reader {
    /// Janela principal do app do campo `key` (a que estava em primeiro
    /// plano quando ele foi lido), para a camada seguir.
    pub fn field_window(&self, key: FieldKey) -> Option<isize> {
        #[cfg(windows)]
        {
            self.inner.field_window(key)
        }
        #[cfg(not(windows))]
        {
            let _ = key;
            None
        }
    }
}

/// Mostra uma janela do app (o sublinhado, o balão) sem tirar o foco do
/// campo em que o usuário digita. `hwnd` é o identificador da janela no
/// Windows; nos outros sistemas não faz nada (devolve `false`).
pub fn show_without_focus(hwnd: isize) -> bool {
    #[cfg(windows)]
    {
        windows::show_without_focus(hwnd);
        true
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        false
    }
}

/// Esconde uma janela mostrada com [`show_without_focus`]. Nos outros
/// sistemas não faz nada (devolve `false`).
pub fn hide_window(hwnd: isize) -> bool {
    #[cfg(windows)]
    {
        windows::hide_window(hwnd);
        true
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        false
    }
}

/// Converte a lista de `double` da UI Automation (x, y, largura, altura, …)
/// em retângulos, sem os vazios.
pub fn rects_from_doubles(values: &[f64]) -> Vec<Rect> {
    let (chunks, _) = values.as_chunks::<4>();
    chunks
        .iter()
        .map(|c| Rect {
            left: c[0].round() as i32,
            top: c[1].round() as i32,
            width: c[2].round() as i32,
            height: c[3].round() as i32,
        })
        .filter(|r| r.width > 0 && r.height > 0)
        .collect()
}

/// Retângulos de um trecho a partir da posição (canto de cima, à esquerda)
/// de cada caractere, como o `EM_POSFROMCHAR` de um campo Edit do Windows
/// devolve. `chars[i]` é a posição do caractere `i` do trecho (`None` se está
/// fora da vista); `after` a do caractere logo depois do trecho. Um retângulo
/// por linha, com a altura `line_height`.
pub fn rects_from_char_positions(
    chars: &[Option<(i32, i32)>],
    after: Option<(i32, i32)>,
    line_height: i32,
) -> Vec<Rect> {
    let line_height = line_height.max(1);
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let Some((x0, y)) = chars[i] else {
            i += 1;
            continue;
        };
        // Caracteres seguidos na mesma linha.
        let mut xs = vec![x0];
        let mut j = i + 1;
        while j < chars.len() {
            match chars[j] {
                Some((x, yy)) if yy == y && x > *xs.last().unwrap() => xs.push(x),
                _ => break,
            }
            j += 1;
        }
        let next_x = if j == chars.len() {
            after
                .filter(|&(x, yy)| yy == y && x > *xs.last().unwrap())
                .map(|(x, _)| x)
        } else {
            None
        };
        let right = next_x.unwrap_or_else(|| {
            // Largura do último caractere: a média dos outros, ou meia linha.
            let last = *xs.last().unwrap();
            let avg = if xs.len() > 1 {
                (last - xs[0]) / (xs.len() as i32 - 1)
            } else {
                line_height / 2
            };
            last + avg.max(1)
        });
        out.push(Rect {
            left: x0,
            top: y,
            width: right - x0,
            height: line_height,
        });
        i = j;
    }
    out
}

/// Palavra lida na imagem do campo (OCR), com o retângulo na tela.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrWord {
    pub text: String,
    pub rect: Rect,
}

/// Palavras do texto: início e tamanho (UTF-16) e a forma normalizada.
fn words_utf16(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    let mut cur: Option<(usize, String)> = None;
    for c in text.chars() {
        if c.is_alphanumeric() {
            match &mut cur {
                Some((_, w)) => w.extend(c.to_lowercase()),
                None => cur = Some((pos, c.to_lowercase().collect())),
            }
        } else if let Some((start, w)) = cur.take() {
            out.push((start, pos - start, w));
        }
        pos += c.len_utf16();
    }
    if let Some((start, w)) = cur {
        out.push((start, pos - start, w));
    }
    out
}

/// Forma normalizada de uma palavra da leitura da tela (sem pontuação nas
/// pontas, minúscula).
fn normalize(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .chars()
        .flat_map(char::to_lowercase)
        .collect()
}

/// Semelhança entre duas palavras (1 = iguais, 0 = nada a ver), pela
/// distância de edição: o OCR às vezes troca uma letra.
fn similarity(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 1.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            let next = (row[j + 1] + 1).min(row[j] + 1).min(prev + cost);
            prev = row[j + 1];
            row[j + 1] = next;
        }
    }
    1.0 - row[b.len()] as f64 / longest as f64
}

/// Acha cada trecho `spans` do texto nas palavras lidas da tela. Cada
/// palavra do trecho é procurada pelo texto dela e pelas vizinhas (a mesma
/// palavra pode aparecer várias vezes); a ordem no texto desempata. Devolve
/// os retângulos de cada trecho, um por linha (vazio se não achou).
pub fn match_ocr(text: &str, spans: &[(usize, usize)], ocr: &[OcrWord]) -> Vec<Vec<Rect>> {
    let tokens = words_utf16(text);
    let seen: Vec<String> = ocr.iter().map(|w| normalize(&w.text)).collect();
    let sim_at = |t: Option<&(usize, usize, String)>, o: Option<&String>| match (t, o) {
        (Some(t), Some(o)) => similarity(&t.2, o),
        _ => 0.0,
    };
    spans
        .iter()
        .map(|&(start, len)| {
            let end = start + len;
            let covered: Vec<usize> = (0..tokens.len())
                .filter(|&i| tokens[i].0 < end && tokens[i].0 + tokens[i].1 > start)
                .collect();
            let Some(&k) = covered.first() else {
                return Vec::new();
            };
            let expected = k as f64 * seen.len() as f64 / tokens.len().max(1) as f64;
            let mut best: Option<(f64, usize)> = None;
            for j in 0..seen.len() {
                let own = sim_at(tokens.get(k), seen.get(j));
                if own < 0.5 {
                    continue;
                }
                let before = if k > 0 && j > 0 {
                    sim_at(tokens.get(k - 1), seen.get(j - 1))
                } else {
                    0.0
                };
                let after = sim_at(tokens.get(k + 1), seen.get(j + 1));
                let distance = (j as f64 - expected).abs() / seen.len().max(1) as f64;
                let score = own * 2.0 + before + after - distance;
                if best.is_none_or(|(b, _)| score > b) {
                    best = Some((score, j));
                }
            }
            let Some((_, j)) = best else {
                return Vec::new();
            };
            // Um retângulo por linha, juntando as palavras do trecho.
            let mut lines: Vec<Rect> = Vec::new();
            for w in ocr.iter().skip(j).take(covered.len()) {
                let r = w.rect;
                match lines.last_mut() {
                    Some(l) if (r.top - l.top).abs() < l.height.max(1) / 2 + 1 => {
                        let right = (l.left + l.width).max(r.left + r.width);
                        let bottom = (l.top + l.height).max(r.top + r.height);
                        l.left = l.left.min(r.left);
                        l.top = l.top.min(r.top);
                        l.width = right - l.left;
                        l.height = bottom - l.top;
                    }
                    _ => lines.push(r),
                }
            }
            lines
        })
        .collect()
}

/// Índice do trecho (início e tamanho) em que o cursor está, incluindo as
/// pontas ("cas|a" e "casa|" contam como dentro de "casa").
pub fn span_at(spans: &[(usize, usize)], caret: usize) -> Option<usize> {
    spans
        .iter()
        .position(|&(start, len)| len > 0 && caret >= start && caret <= start + len)
}

/// Nome do processo sem caminho, sem ".exe" e em minúsculas.
pub fn process_key(name: &str) -> String {
    let base = name.rsplit(['\\', '/']).next().unwrap_or(name).trim();
    let lower = base.to_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

/// O processo está na lista de excluídos.
pub fn is_excluded(process: &str, excluded: &[String]) -> bool {
    let key = process_key(process);
    !key.is_empty() && excluded.iter().any(|e| process_key(e) == key)
}

/// Apps excluídos por padrão: gerenciadores de senhas.
pub const DEFAULT_EXCLUDED_APPS: &[&str] = &[
    "1Password.exe",
    "Bitwarden.exe",
    "Dashlane.exe",
    "KeePass.exe",
    "KeePassXC.exe",
    "LastPass.exe",
    "ProtonPass.exe",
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
}

impl Watcher {
    pub fn new(idle: Duration) -> Watcher {
        Watcher {
            idle,
            current: None,
            checked: None,
        }
    }

    /// Registra uma leitura. Devolve `true` quando é hora de verificar.
    pub fn observe(&mut self, key: FieldKey, hash: u64, now: Instant) -> bool {
        match self.current {
            Some((k, h, since)) if k == key && h == hash => {
                if now.duration_since(since) >= self.idle && self.checked != Some((key, hash)) {
                    self.checked = Some((key, hash));
                    return true;
                }
                false
            }
            _ => {
                self.current = Some((key, hash, now));
                false
            }
        }
    }

    /// O foco saiu de um campo de texto: a próxima volta a ele conta como
    /// mudança (e o texto é verificado de novo se tiver mudado).
    pub fn forget(&mut self) {
        self.current = None;
    }

    /// Esquece também a última verificação (ao mudar as configurações).
    pub fn reset(&mut self) {
        self.current = None;
        self.checked = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_names_compare_without_path_case_or_exe() {
        assert_eq!(
            process_key(r"C:\Program Files\KeePass\KeePass.EXE"),
            "keepass"
        );
        assert_eq!(process_key("chrome"), "chrome");
        let list = vec!["KeePass.exe".to_string(), "banco".to_string()];
        assert!(is_excluded("keepass.exe", &list));
        assert!(is_excluded(r"D:\apps\Banco.exe", &list));
        assert!(!is_excluded("chrome.exe", &list));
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
        let key = FieldKey {
            pid: 1,
            window: 2,
            control: 3,
            runtime: 4,
        };
        let mut w = Watcher::new(Duration::from_millis(1000));
        assert!(!w.observe(key, 10, ms(0)));
        assert!(!w.observe(key, 11, ms(400))); // ainda digitando
        assert!(!w.observe(key, 11, ms(1000)));
        assert!(w.observe(key, 11, ms(1400))); // parado por 1 s
        assert!(!w.observe(key, 11, ms(3000))); // já verificado
        // Outro campo com o mesmo texto conta como novo.
        let other = FieldKey { control: 9, ..key };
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
    fn rects_and_caret_positions() {
        let rects = rects_from_doubles(&[10.0, 20.4, 30.0, 15.0, 0.0, 0.0, 0.0, 0.0, 5.0]);
        assert_eq!(
            rects,
            [Rect {
                left: 10,
                top: 20,
                width: 30,
                height: 15
            }]
        );
        let spans = [(3, 2), (10, 4)];
        assert_eq!(span_at(&spans, 3), Some(0));
        assert_eq!(span_at(&spans, 5), Some(0));
        assert_eq!(span_at(&spans, 6), None);
        assert_eq!(span_at(&spans, 12), Some(1));
        assert_eq!(span_at(&[(0, 0)], 0), None);
    }

    #[test]
    fn hash_changes_with_the_text() {
        assert_eq!(text_hash("oi"), text_hash("oi"));
        assert_ne!(text_hash("oi"), text_hash("oi!"));
    }

    #[test]
    fn char_positions_make_one_rect_per_line() {
        // "abc" numa linha, com o caractere seguinte em x=40.
        let r = rects_from_char_positions(
            &[Some((10, 5)), Some((20, 5)), Some((30, 5))],
            Some((40, 5)),
            18,
        );
        assert_eq!(
            r,
            vec![Rect {
                left: 10,
                top: 5,
                width: 30,
                height: 18
            }]
        );
        // Sem o seguinte (fim do texto): a largura média.
        let r = rects_from_char_positions(&[Some((10, 5)), Some((20, 5))], None, 18);
        assert_eq!(r[0].width, 20);
        // Quebra de linha no meio e caractere fora da vista.
        let r = rects_from_char_positions(
            &[
                Some((50, 5)),
                Some((60, 5)),
                None,
                Some((0, 23)),
                Some((10, 23)),
            ],
            Some((20, 23)),
            18,
        );
        assert_eq!(r.len(), 2);
        assert_eq!(
            r[1],
            Rect {
                left: 0,
                top: 23,
                width: 20,
                height: 18
            }
        );
        // Um caractere só, sem o seguinte: meia linha.
        let r = rects_from_char_positions(&[Some((0, 0))], None, 20);
        assert_eq!(r[0].width, 10);
    }

    fn ow(text: &str, left: i32, top: i32) -> OcrWord {
        OcrWord {
            text: text.into(),
            rect: Rect {
                left,
                top,
                width: text.len() as i32 * 10,
                height: 20,
            },
        }
    }

    #[test]
    fn ocr_words_are_matched_by_text_and_neighbours() {
        let text = "eu estou escrevendo erado e erado de novo";
        let ocr = vec![
            ow("eu", 0, 0),
            ow("estou", 30, 0),
            ow("escrevendo", 90, 0),
            ow("erado", 200, 0),
            ow("e", 260, 0),
            // O OCR leu a segunda ocorrência com uma letra trocada.
            ow("erad0", 0, 30),
            ow("de", 60, 30),
            ow("novo,", 90, 30),
        ];
        // Primeiro "erado" (offset 20) e o segundo (offset 28).
        let r = match_ocr(text, &[(20, 5), (28, 5)], &ocr);
        assert_eq!(r[0][0].left, 200);
        assert_eq!(r[1][0].top, 30);
        // Trecho de duas palavras numa linha: um retângulo só.
        let r = match_ocr(text, &[(3, 16)], &ocr);
        assert_eq!(
            r[0],
            vec![Rect {
                left: 30,
                top: 0,
                width: 160,
                height: 20
            }]
        );
        // Palavra que não está na imagem (rolada para fora): vazio.
        let r = match_ocr("algo xyzabc", &[(5, 6)], &ocr);
        assert!(r[0].is_empty());
    }

    #[test]
    fn similarity_tolerates_one_wrong_letter() {
        assert!(similarity("erado", "erad0") >= 0.8);
        assert!(similarity("casa", "mesa") < 0.6);
    }
}
