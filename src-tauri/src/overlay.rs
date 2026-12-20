//! Sublinhado e balão do corretor no PC inteiro (fase 8C).
//!
//! - `overlay`: janela transparente, sem borda, sempre no topo, que não
//!   recebe foco nem cliques (os cliques passam para o app de baixo). Fica
//!   sobre o campo em que o usuário digita e desenha uma onda vermelha (na cor
//!   do tipo de erro) sob cada trecho marcado. Nada do que o usuário escreveu
//!   é alterado.
//! - `balloon`: janela pequena, que também não rouba o foco, com a explicação
//!   do erro em que o usuário clicou (o cursor de texto parado dentro dele):
//!   tipo, regra, correção e link para o verbete.
//!
//! - `badge`: selo pequeno no canto do campo com o número de erros. Aparece
//!   mesmo nos apps que não dão a posição das palavras (sem sublinhado);
//!   um clique abre o balão com a lista dos erros. Também não rouba o foco.
//!
//! As janelas são criadas na primeira vez que o corretor tem algo a mostrar.

use focus_text::Rect;
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Runtime, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

pub const OVERLAY: &str = "overlay";
pub const BALLOON: &str = "balloon";
pub const BADGE: &str = "badge";
pub const BADGE_EVENT: &str = "badge-count";
pub const MARKS_EVENT: &str = "overlay-marks";
pub const BALLOON_EVENT: &str = "balloon-issue";

/// Folga abaixo do campo para a onda da última linha (pixels físicos).
const BOTTOM_PAD: i32 = 6;
/// Tamanho do balão em pixels lógicos.
const BALLOON_W: f64 = 380.0;
const BALLOON_H: f64 = 260.0;
/// Tamanho do selo em pixels lógicos.
const BADGE_W: f64 = 92.0;
const BADGE_H: f64 = 28.0;
/// Distância do selo à borda do campo, em pixels lógicos.
const BADGE_MARGIN: f64 = 6.0;

/// Último conteúdo mandado às duas janelas, para quando elas acabam de abrir
/// e ainda não ouviam os eventos.
#[derive(Default)]
pub struct OverlayState {
    marks: std::sync::Mutex<Vec<Mark>>,
    balloon: std::sync::Mutex<Option<BalloonIssue>>,
    /// Trecho (ou selo) ao lado do qual o balão abriu, para reposicioná-lo
    /// quando ele muda de altura.
    balloon_anchor: std::sync::Mutex<Option<Rect>>,
    badge: std::sync::Mutex<Option<BadgeCount>>,
}

/// Conteúdo do selo: quantos erros e o tipo do primeiro (a cor).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BadgeCount {
    pub count: usize,
    pub category: grammar_core::Category,
}

/// Um trecho sublinhado, com os retângulos relativos à janela do sublinhado.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mark {
    /// Índice do erro na última verificação.
    pub index: usize,
    pub category: grammar_core::Category,
    pub rects: Vec<Rect>,
}

/// Onde pôr a janela do sublinhado e os trechos dentro dela. `field` é o
/// retângulo do campo; `spans[i]` os retângulos do erro `i` na tela. Trechos
/// fora do campo (rolados para fora da vista) ficam de fora. `None` se não há
/// nada visível.
pub fn layout(
    field: Rect,
    spans: &[(usize, grammar_core::Category, Vec<Rect>)],
) -> Option<(Rect, Vec<Mark>)> {
    let area = if field.width > 0 && field.height > 0 {
        field
    } else {
        // Sem o retângulo do campo: a união dos trechos.
        let all: Vec<Rect> = spans
            .iter()
            .flat_map(|(_, _, r)| r.iter().copied())
            .collect();
        let left = all.iter().map(|r| r.left).min()?;
        let top = all.iter().map(|r| r.top).min()?;
        let right = all.iter().map(|r| r.left + r.width).max()?;
        let bottom = all.iter().map(|r| r.top + r.height).max()?;
        Rect {
            left,
            top,
            width: right - left,
            height: bottom - top,
        }
    };
    let window = Rect {
        height: area.height + BOTTOM_PAD,
        ..area
    };
    let mut marks = Vec::new();
    for (index, category, rects) in spans {
        let inside: Vec<Rect> = rects
            .iter()
            .filter_map(|r| clip(*r, area))
            .map(|r| Rect {
                left: r.left - window.left,
                top: r.top - window.top,
                ..r
            })
            .collect();
        if !inside.is_empty() {
            marks.push(Mark {
                index: *index,
                category: *category,
                rects: inside,
            });
        }
    }
    (!marks.is_empty()).then_some((window, marks))
}

/// Parte de `r` dentro de `area` (só se o trecho está ao menos metade dentro
/// na vertical, para não sublinhar a linha cortada no topo do campo).
fn clip(r: Rect, area: Rect) -> Option<Rect> {
    let left = r.left.max(area.left);
    let right = (r.left + r.width).min(area.left + area.width);
    let top = r.top.max(area.top);
    let bottom = (r.top + r.height).min(area.top + area.height);
    if right <= left || bottom <= top || (bottom - top) * 2 < r.height {
        return None;
    }
    Some(Rect {
        left,
        top: r.top,
        width: right - left,
        height: r.height,
    })
}

/// Onde pôr o balão: logo abaixo do trecho; se não couber, acima; sempre
/// dentro da área útil do monitor. Tudo em pixels físicos.
pub fn balloon_position(word: Rect, size: (i32, i32), work: Rect) -> (i32, i32) {
    let (w, h) = size;
    let mut x = word.left;
    let mut y = word.top + word.height + 4;
    if y + h > work.top + work.height {
        y = word.top - h - 4;
    }
    x = x.min(work.left + work.width - w).max(work.left);
    y = y.min(work.top + work.height - h).max(work.top);
    (x, y)
}

fn window<R: Runtime>(app: &AppHandle<R>, label: &str) -> Option<WebviewWindow<R>> {
    if let Some(w) = app.get_webview_window(label) {
        return Some(w);
    }
    let overlay = label == OVERLAY;
    let transparent = overlay || label == BADGE;
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title("Dicionário")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .visible(false)
        .shadow(!transparent)
        .transparent(transparent)
        .inner_size(BALLOON_W, BALLOON_H);
    match builder.build() {
        Ok(w) => {
            if overlay {
                let _ = w.set_ignore_cursor_events(true);
            }
            Some(w)
        }
        Err(e) => {
            eprintln!("corretor global: janela {label}: {e}");
            None
        }
    }
}

/// Mostra o sublinhado sobre `area` (pixels físicos da tela).
pub fn show_marks<R: Runtime>(app: &AppHandle<R>, area: Rect, marks: &[Mark]) {
    let Some(w) = window(app, OVERLAY) else {
        return;
    };
    let _ = w.set_position(PhysicalPosition::new(area.left, area.top));
    let _ = w.set_size(PhysicalSize::new(
        area.width.max(1) as u32,
        area.height.max(1) as u32,
    ));
    if let Some(st) = app.try_state::<OverlayState>() {
        *st.marks.lock().unwrap() = marks.to_vec();
    }
    let payload = MarksPayload {
        marks: marks.to_vec(),
        styles: crate::monitor::underline_styles(app),
    };
    let _ = app.emit_to(OVERLAY, MARKS_EVENT, payload);
    if !w.is_visible().unwrap_or(false) {
        show_quietly(&w);
    }
}

/// O que a janela do sublinhado desenha: os trechos e a aparência de cada
/// tipo de erro (das Configurações).
#[derive(Debug, Clone, Serialize)]
pub struct MarksPayload {
    pub marks: Vec<Mark>,
    pub styles: crate::settings::UnderlineStyles,
}

/// Mostra a janela sem tirar o foco do app em que o usuário digita. Sem
/// isso, o Windows ativa a janela nova, o campo perde o foco e o
/// sublinhado some logo em seguida.
///
/// A janela é mostrada direto pelo Windows (sem o `show()` do Tauri, que
/// ativa a janela), então o conteúdo do WebView2 também precisa ser ligado
/// aqui: o `hide()` do Tauri o desliga, e sem isso a janela aparece vazia.
fn show_quietly<R: Runtime>(w: &WebviewWindow<R>) {
    #[cfg(windows)]
    if let Ok(hwnd) = w.hwnd() {
        let _ = w.with_webview(|webview| unsafe {
            let _ = webview.controller().SetIsVisible(true);
        });
        if focus_text::show_without_focus(hwnd.0 as isize) {
            return;
        }
    }
    let _ = w.show();
}

/// Esconde uma janela mostrada por [`show_quietly`]: pelo Windows (o
/// `hide()` do Tauri não sabe que ela está aberta) e pelo Tauri, que desliga
/// o conteúdo do WebView2.
fn hide_quietly<R: Runtime>(w: &WebviewWindow<R>) {
    #[cfg(windows)]
    if let Ok(hwnd) = w.hwnd() {
        focus_text::hide_window(hwnd.0 as isize);
    }
    let _ = w.hide();
}

pub fn hide_marks<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(OVERLAY)
        && w.is_visible().unwrap_or(false)
    {
        let _ = app.emit_to(
            OVERLAY,
            MARKS_EVENT,
            MarksPayload {
                marks: Vec::new(),
                styles: crate::monitor::underline_styles(app),
            },
        );
        hide_quietly(&w);
    }
}

/// Erros mostrados no balão (sem a frase): todos os do campo, abertos no
/// erro `index` (as setas do balão passam para os outros).
#[derive(Debug, Clone, Serialize)]
pub struct BalloonIssue {
    pub issues: Vec<grammar_core::Issue>,
    pub index: usize,
}

/// Monitor do ponto (ou o principal): escala e área útil em pixels físicos.
fn monitor_at<R: Runtime>(app: &AppHandle<R>, x: i32, y: i32) -> Option<(f64, Rect)> {
    let m = app
        .monitor_from_point(x as f64, y as f64)
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten())?;
    let area = m.work_area();
    Some((
        m.scale_factor(),
        Rect {
            left: area.position.x,
            top: area.position.y,
            width: area.size.width as i32,
            height: area.size.height as i32,
        },
    ))
}

/// Canto do selo: dentro do campo, embaixo à direita; num campo baixo
/// demais (uma linha só), logo à direita dele. Sempre dentro da tela.
pub fn badge_position(field: Rect, size: (i32, i32), margin: i32, work: Rect) -> (i32, i32) {
    let (w, h) = size;
    let (mut x, mut y) = if field.height >= h * 2 {
        (
            field.left + field.width - w - margin,
            field.top + field.height - h - margin,
        )
    } else {
        (
            field.left + field.width + margin,
            field.top + (field.height - h) / 2,
        )
    };
    x = x.clamp(work.left, (work.left + work.width - w).max(work.left));
    y = y.clamp(work.top, (work.top + work.height - h).max(work.top));
    (x, y)
}

/// Mostra o selo com o número de erros no canto do campo. Devolve onde ele
/// ficou (pixels físicos), para o balão abrir ao lado.
pub fn show_badge<R: Runtime>(app: &AppHandle<R>, field: Rect, count: BadgeCount) -> Option<Rect> {
    if field.width <= 0 || field.height <= 0 {
        return None;
    }
    let w = window(app, BADGE)?;
    let (scale, work) = monitor_at(app, field.left + field.width / 2, field.top)?;
    let size = ((BADGE_W * scale) as i32, (BADGE_H * scale) as i32);
    let (x, y) = badge_position(field, size, (BADGE_MARGIN * scale) as i32, work);
    let _ = w.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32));
    let _ = w.set_position(PhysicalPosition::new(x, y));
    if let Some(st) = app.try_state::<OverlayState>() {
        *st.badge.lock().unwrap() = Some(count.clone());
    }
    let _ = app.emit_to(BADGE, BADGE_EVENT, count);
    if !w.is_visible().unwrap_or(false) {
        show_quietly(&w);
    }
    Some(Rect {
        left: x,
        top: y,
        width: size.0,
        height: size.1,
    })
}

pub fn hide_badge<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(BADGE)
        && w.is_visible().unwrap_or(false)
    {
        hide_quietly(&w);
    }
}

/// Abre o balão perto do trecho `word` (pixels físicos), no erro `index`.
pub fn show_balloon<R: Runtime>(
    app: &AppHandle<R>,
    issues: &[grammar_core::Issue],
    index: usize,
    word: Rect,
) {
    let Some(w) = window(app, BALLOON) else {
        return;
    };
    let center = (word.left + word.width / 2, word.top + word.height / 2);
    if let Some((scale, work)) = monitor_at(app, center.0, center.1) {
        let size = ((BALLOON_W * scale) as i32, (BALLOON_H * scale) as i32);
        let (x, y) = balloon_position(word, size, work);
        let _ = w.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32));
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
    if let Some(st) = app.try_state::<OverlayState>() {
        *st.balloon_anchor.lock().unwrap() = Some(word);
    }
    let issues: Vec<_> = issues
        .iter()
        .map(|i| {
            let mut i = i.clone();
            i.sentence.clear();
            i
        })
        .collect();
    let index = index.min(issues.len().saturating_sub(1));
    let payload = BalloonIssue { issues, index };
    if let Some(st) = app.try_state::<OverlayState>() {
        *st.balloon.lock().unwrap() = Some(payload.clone());
    }
    let _ = app.emit_to(BALLOON, BALLOON_EVENT, payload);
    show_quietly(&w);
}

pub fn hide_balloon<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(BALLOON)
        && w.is_visible().unwrap_or(false)
    {
        hide_quietly(&w);
    }
}

pub fn hide_all<R: Runtime>(app: &AppHandle<R>) {
    hide_marks(app);
    hide_balloon(app);
    hide_badge(app);
}

/// Sublinhado atual (a janela pede ao abrir).
#[tauri::command]
pub fn overlay_marks(app: AppHandle) -> MarksPayload {
    MarksPayload {
        marks: app.state::<OverlayState>().marks.lock().unwrap().clone(),
        styles: crate::monitor::underline_styles(&app),
    }
}

/// Erro atual do balão (a janela pede ao abrir).
#[tauri::command]
pub fn balloon_issue(app: AppHandle) -> Option<BalloonIssue> {
    app.state::<OverlayState>().balloon.lock().unwrap().clone()
}

/// Altura do balão em pixels lógicos: a do conteúdo, entre estes limites.
const BALLOON_MIN_H: f64 = 120.0;
const BALLOON_MAX_H: f64 = 640.0;

/// O balão mediu o conteúdo: ajusta a altura para mostrar tudo sem rolar
/// (até um limite) e reposiciona ao lado do trecho.
#[tauri::command]
pub fn balloon_fit(app: AppHandle, height: f64) {
    let Some(w) = app.get_webview_window(BALLOON) else {
        return;
    };
    let Some(word) = *app.state::<OverlayState>().balloon_anchor.lock().unwrap() else {
        return;
    };
    let height = if height.is_finite() {
        height.clamp(BALLOON_MIN_H, BALLOON_MAX_H)
    } else {
        BALLOON_H
    };
    let center = (word.left + word.width / 2, word.top + word.height / 2);
    let Some((scale, work)) = monitor_at(&app, center.0, center.1) else {
        return;
    };
    let size = ((BALLOON_W * scale) as i32, (height * scale).ceil() as i32);
    let (x, y) = balloon_position(word, size, work);
    let _ = w.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32));
    let _ = w.set_position(PhysicalPosition::new(x, y));
}

/// Número de erros do selo (a janela pede ao abrir).
#[tauri::command]
pub fn badge_count(app: AppHandle) -> Option<BadgeCount> {
    app.state::<OverlayState>().badge.lock().unwrap().clone()
}

/// Clique no selo: abre o balão com a lista dos erros.
#[tauri::command]
pub fn badge_open(app: AppHandle) {
    crate::monitor::badge_clicked(&app);
}

/// Fecha o balão (botão "Fechar" ou depois de uma ação nele).
#[tauri::command]
pub fn balloon_hide(app: AppHandle) {
    hide_balloon(&app);
    crate::monitor::balloon_closed(&app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use grammar_core::Category;

    fn r(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect {
            left,
            top,
            width,
            height,
        }
    }

    #[test]
    fn marks_are_relative_to_the_field_and_clipped() {
        let field = r(100, 200, 300, 60);
        let spans = vec![
            (0, Category::Spelling, vec![r(110, 210, 40, 18)]),
            // Duas linhas, a segunda passando da borda direita.
            (
                1,
                Category::Grammar,
                vec![r(380, 210, 30, 18), r(100, 230, 20, 18)],
            ),
            // Rolado para fora da vista.
            (2, Category::Style, vec![r(110, 300, 40, 18)]),
        ];
        let (window, marks) = layout(field, &spans).unwrap();
        assert_eq!(window, r(100, 200, 300, 66));
        assert_eq!(marks.len(), 2);
        assert_eq!(marks[0].rects, [r(10, 10, 40, 18)]);
        assert_eq!(marks[1].rects, [r(280, 10, 20, 18), r(0, 30, 20, 18)]);
    }

    #[test]
    fn nothing_visible_means_no_overlay() {
        let spans = vec![(0, Category::Spelling, vec![])];
        assert!(layout(r(0, 0, 100, 20), &spans).is_none());
        // Sem retângulo do campo, usa a união dos trechos.
        let spans = vec![
            (0, Category::Spelling, vec![r(10, 10, 20, 10)]),
            (1, Category::Spelling, vec![r(50, 30, 10, 10)]),
        ];
        let (window, marks) = layout(Rect::default(), &spans).unwrap();
        assert_eq!(window, r(10, 10, 50, 36));
        assert_eq!(marks[1].rects, [r(40, 20, 10, 10)]);
    }

    #[test]
    fn balloon_goes_below_or_above_the_word() {
        let work = r(0, 0, 1920, 1040);
        assert_eq!(
            balloon_position(r(100, 100, 40, 20), (380, 260), work),
            (100, 124)
        );
        // Perto do fim da tela: acima da palavra.
        assert_eq!(
            balloon_position(r(100, 900, 40, 20), (380, 260), work),
            (100, 636)
        );
        // Perto da borda direita: encostado nela.
        assert_eq!(
            balloon_position(r(1800, 100, 40, 20), (380, 260), work),
            (1540, 124)
        );
    }

    #[test]
    fn badge_sits_inside_tall_fields_and_beside_short_ones() {
        let work = r(0, 0, 1920, 1040);
        // Campo alto: dentro, embaixo à direita.
        assert_eq!(
            badge_position(r(100, 100, 600, 400), (90, 28), 6, work),
            (604, 466)
        );
        // Campo de uma linha: à direita, centrado na altura.
        assert_eq!(
            badge_position(r(100, 100, 300, 30), (90, 28), 6, work),
            (406, 101)
        );
        // Encostado na borda da tela: fica dentro.
        assert_eq!(
            badge_position(r(1800, 100, 300, 30), (90, 28), 6, work).0,
            1830
        );
    }
}
