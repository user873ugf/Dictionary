//! O que o plugin desenha: as marcas de cada erro e o selo "N erros", na
//! aparência escolhida nas Configurações.

use focus_text::{Located, Rect};
use grammar_core::Issue;

use crate::settings::{
    BadgeContent, BadgeFill, BadgePosition, BadgeShape, BadgeStyle, LineStyle, MarkStyle,
    UnderlineStyles,
};

/// Distância do selo à borda do campo e ao texto, em pixels lógicos.
const BADGE_MARGIN: i32 = 6;
/// Letra clara e letra escura do selo.
const LIGHT: u32 = 0xffffff;
const DARK: u32 = 0x212121;

/// Um desenho pronto para mandar ao plugin.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub command: String,
    /// Erros com pelo menos um pedaço à vista.
    pub marked: usize,
    /// Onde ficou o selo, contado do canto da janela.
    pub badge: Option<Rect>,
}

/// Monta o desenho. `None` se o programa não está numa janela do Hyprland.
pub fn draw(
    located: &Located,
    issues: &[Issue],
    styles: &UnderlineStyles,
    badge_style: &BadgeStyle,
) -> Option<Drawing> {
    let window = located.window.as_ref()?;
    let mut command = format!("marcar {window}");
    if located.address_bar {
        // A lista de sugestões fica por cima da barra e recebe o mouse no lugar
        // dela.
        command.push_str(" lista");
    }
    let badge = issues
        .first()
        .filter(|_| badge_style.visible)
        .and_then(|first| {
            let size = badge_size(badge_style, issues.len());
            let rect = badge_rect(located, size, badge_style.position)?;
            let color = if badge_style.auto_color {
                &styles.get(first.category).color
            } else {
                &badge_style.color
            };
            command.push_str(&badge_command(rect, issues.len(), color, badge_style));
            Some(rect)
        });
    let mut marked = 0;
    for (index, (rects, issue)) in located.rects.iter().zip(issues).enumerate() {
        let style = styles.get(issue.category);
        let visible: Vec<Rect> = rects
            .iter()
            .filter_map(|r| clip(*r, located.field))
            .collect();
        marked += usize::from(!visible.is_empty());
        for r in visible {
            command.push_str(&mark(index, r, style));
        }
    }
    Some(Drawing {
        command,
        marked,
        badge,
    })
}

fn mark(index: usize, r: Rect, style: &MarkStyle) -> String {
    let line = match style.line {
        LineStyle::Wavy => "wavy",
        LineStyle::Straight => "straight",
        LineStyle::Dotted => "dotted",
        LineStyle::Dashed => "dashed",
        LineStyle::Double => "double",
        LineStyle::None => "none",
    };
    let background = if style.background {
        style.background_opacity
    } else {
        0
    };
    format!(
        " {},{},{},{},{index},{line},{},{},{}",
        r.left,
        r.top,
        r.width,
        r.height,
        style.thickness,
        argb(&style.color, style.line_opacity),
        argb(&style.color, background),
    )
}

/// "#e53935" com 90% vira "e6e53935".
fn argb(color: &str, opacity: u8) -> String {
    let alpha = (u32::from(opacity.min(100)) * 255 + 50) / 100;
    format!(
        "{alpha:02x}{}",
        color.trim_start_matches('#').to_lowercase()
    )
}

/// Parte do trecho dentro do campo, na horizontal. As linhas fora da vista já
/// saíram na leitura.
fn clip(r: Rect, field: Rect) -> Option<Rect> {
    if field.is_empty() {
        return Some(r);
    }
    let left = r.left.max(field.left);
    let right = (r.left + r.width).min(field.left + field.width);
    (right > left).then_some(Rect {
        left,
        width: right - left,
        ..r
    })
}

/// " selo:x,y,largura,altura,erros,conteúdo,raio,bolinha,fundo,borda,letra".
fn badge_command(r: Rect, count: usize, color: &str, style: &BadgeStyle) -> String {
    let accent = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0xe53935);
    let (dot, background, text) = match style.fill {
        BadgeFill::Tinted => (accent, mix(accent, LIGHT, 14), DARK),
        BadgeFill::Dark => (accent, DARK, LIGHT),
        BadgeFill::Solid => {
            let text = if is_light(accent) { DARK } else { LIGHT };
            (text, accent, text)
        }
    };
    let border = match style.fill {
        _ if !style.border => background,
        BadgeFill::Solid => mix(DARK, accent, 35),
        _ => mix(accent, background, 70),
    };
    let radius = match style.shape {
        BadgeShape::Pill => r.height / 2,
        BadgeShape::Rounded => r.height / 4,
        BadgeShape::Square => 0,
    };
    let content = match style.content {
        BadgeContent::Full => "completo",
        BadgeContent::Number => "numero",
        BadgeContent::Dot => "bola",
    };
    let argb = |color: u32| argb(&format!("{color:06x}"), style.opacity);
    format!(
        " selo:{},{},{},{},{count},{content},{radius},{},{},{},{}",
        r.left,
        r.top,
        r.width,
        r.height,
        argb(dot),
        argb(background),
        argb(border),
        argb(text),
    )
}

/// `percent` de `a` por cima de `b`.
fn mix(a: u32, b: u32, percent: u32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |out, shift| {
        let channel = |c: u32| (c >> shift) & 0xff;
        let mixed = (channel(a) * percent + channel(b) * (100 - percent) + 50) / 100;
        out | (mixed << shift)
    })
}

/// Uma letra escura se lê melhor que uma branca por cima desta cor.
fn is_light(color: u32) -> bool {
    let channel = |shift: u32| (color >> shift) & 0xff;
    channel(16) * 299 + channel(8) * 587 + channel(0) * 114 > 160 * 1000
}

/// Largura e altura do selo. O texto "99+ erros" cabe em 92 por 28.
fn badge_size(style: &BadgeStyle, count: usize) -> (i32, i32) {
    let height = i32::from(style.size);
    let width = match style.content {
        BadgeContent::Full => height * 92 / 28,
        BadgeContent::Number if count > 9 => height * 58 / 28,
        BadgeContent::Number => height * 44 / 28,
        BadgeContent::Dot => height,
    };
    (width, height)
}

/// Lugar do selo, sempre dentro da janela. No automático ele fica no canto
/// direito de dentro do campo, longe dos botões que os programas põem do lado
/// de fora; se o texto de um campo baixo chega até ali, fica acima do campo.
fn badge_rect(located: &Located, (w, h): (i32, i32), position: BadgePosition) -> Option<Rect> {
    let (window_w, window_h) = located.window_size?;
    let field = located.field;
    // O campo pode passar da janela (uma página comprida): vale a parte à vista.
    let left = field.left.max(0);
    let top = field.top.max(0);
    let right = (field.left + field.width).min(window_w);
    let bottom = (field.top + field.height).min(window_h);
    if right <= left || bottom <= top {
        return None;
    }
    // Até a altura de uma caixa de mensagem com uma linha (56 px no Discord).
    let low = bottom - top < h * 5 / 2;
    let end = right - w - BADGE_MARGIN;
    let middle = top + (bottom - top - h) / 2;
    let (above, below) = (top - h - BADGE_MARGIN, bottom + BADGE_MARGIN);
    let position = match position {
        BadgePosition::Auto if low => {
            let text_end = located.text.map(|t| t.left + t.width);
            let free = text_end.is_some_and(|x| x + BADGE_MARGIN <= end);
            if free {
                BadgePosition::Inside
            } else if above >= 0 {
                BadgePosition::Above
            } else {
                BadgePosition::Below
            }
        }
        BadgePosition::Auto => BadgePosition::Inside,
        chosen => chosen,
    };
    let (x, y) = match position {
        BadgePosition::Above => (end, above),
        BadgePosition::Below => (end, below),
        BadgePosition::Beside => (right + BADGE_MARGIN, middle),
        BadgePosition::Inside | BadgePosition::Auto if low => (end, middle),
        BadgePosition::Inside | BadgePosition::Auto => (end, bottom - h - BADGE_MARGIN),
    };
    Some(Rect {
        left: x.min(window_w - w).max(0),
        top: y.min(window_h - h).max(0),
        width: w,
        height: h,
    })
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

    fn issue(category: Category) -> Issue {
        Issue {
            offset: 0,
            length: 1,
            error: "x".into(),
            message: String::new(),
            short_message: None,
            replacements: vec![],
            category,
            category_name: String::new(),
            rule_id: "R".into(),
            rule: String::new(),
            issue_type: String::new(),
            sentence: String::new(),
            urls: vec![],
            language: "pt-BR".into(),
        }
    }

    #[test]
    fn command_has_the_badge_and_each_mark() {
        let located = Located {
            window: Some("0xabc".into()),
            window_at: Some((20, 20)),
            window_size: Some((600, 700)),
            field: r(10, 50, 300, 200),
            positions: true,
            rects: vec![
                vec![r(12, 60, 40, 18)],
                // Duas linhas, a primeira passando da borda do campo.
                vec![r(290, 60, 40, 18), r(10, 80, 20, 18)],
                // Fora da vista.
                vec![],
            ],
            text: None,
            address_bar: false,
        };
        let mut styles = UnderlineStyles::default();
        styles.grammar.line = LineStyle::Wavy;
        styles.grammar.background = false;
        let issues = [
            issue(Category::Spelling),
            issue(Category::Grammar),
            issue(Category::Style),
        ];
        let drawing = draw(&located, &issues, &styles, &BadgeStyle::default()).unwrap();
        assert_eq!(
            drawing.command,
            "marcar 0xabc selo:212,216,92,28,3,completo,14,ffe53935,fffbe3e3,ffec6c69,ff212121 \
             12,60,40,18,0,straight,3,e6e53935,26e53935 \
             290,60,20,18,1,wavy,3,e6ef8f00,00ef8f00 \
             10,80,20,18,1,wavy,3,e6ef8f00,00ef8f00"
        );
        assert_eq!(drawing.marked, 2);
        assert_eq!(drawing.badge, Some(r(212, 216, 92, 28)));
    }

    fn field(field: Rect, text: Option<Rect>) -> Located {
        Located {
            window: Some("0xabc".into()),
            window_at: Some((0, 0)),
            window_size: Some((1000, 800)),
            field,
            positions: true,
            rects: vec![],
            text,
            address_bar: false,
        }
    }

    #[test]
    fn badge_stays_away_from_the_text_and_the_buttons() {
        let place = |f: Rect, text: Option<Rect>| {
            badge_rect(&field(f, text), (92, 28), BadgePosition::Auto)
        };
        // Campo alto: embaixo à direita.
        let tall = r(100, 100, 600, 400);
        assert_eq!(place(tall, None), Some(r(602, 466, 92, 28)));
        // Uma linha: dentro, à direita, centrado na altura.
        let line = r(100, 100, 600, 24);
        assert_eq!(
            place(line, Some(r(100, 102, 200, 20))),
            Some(r(602, 98, 92, 28))
        );
        // A caixa do Discord tem 56 de altura: o selo fica na linha do texto.
        assert_eq!(
            place(r(100, 100, 600, 56), Some(r(110, 118, 200, 20))),
            Some(r(602, 114, 92, 28))
        );
        // O texto chega até ali, ou não se sabe: acima.
        let above = Some(r(602, 66, 92, 28));
        assert_eq!(place(line, Some(r(100, 102, 520, 20))), above);
        assert_eq!(place(line, None), above);
        // Sem espaço acima: embaixo.
        assert_eq!(place(r(100, 5, 600, 24), None), Some(r(602, 35, 92, 28)));
        // Campo que passa do fim da janela, e fora dela.
        assert_eq!(
            place(r(0, 100, 1000, 3000), None),
            Some(r(902, 766, 92, 28))
        );
        assert_eq!(place(r(0, 900, 1000, 100), None), None);
    }

    #[test]
    fn badge_goes_where_the_user_chose() {
        let place = |position| {
            let line = r(100, 100, 600, 24);
            badge_rect(&field(line, None), (92, 28), position).map(|b| (b.left, b.top))
        };
        assert_eq!(place(BadgePosition::Inside), Some((602, 98)));
        assert_eq!(place(BadgePosition::Above), Some((602, 66)));
        assert_eq!(place(BadgePosition::Below), Some((602, 130)));
        assert_eq!(place(BadgePosition::Beside), Some((706, 98)));
    }

    #[test]
    fn badge_style_reaches_the_plugin() {
        let mut located = field(r(0, 0, 500, 300), None);
        located.address_bar = true;
        let issues = [issue(Category::Spelling)];
        let command = |style: &BadgeStyle| {
            draw(&located, &issues, &UnderlineStyles::default(), style)
                .unwrap()
                .command
        };
        let mut style = BadgeStyle {
            auto_color: false,
            color: "#FFEB3B".into(),
            fill: BadgeFill::Solid,
            border: false,
            opacity: 50,
            size: 20,
            shape: BadgeShape::Square,
            content: BadgeContent::Dot,
            ..BadgeStyle::default()
        };
        // Amarelo pede letra escura.
        assert_eq!(
            command(&style),
            "marcar 0xabc lista selo:474,274,20,20,1,bola,0,80212121,80ffeb3b,80ffeb3b,80212121"
        );
        style.visible = false;
        assert_eq!(command(&style), "marcar 0xabc lista");
    }
}
