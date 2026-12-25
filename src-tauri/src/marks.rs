//! O que o plugin desenha: as marcas de cada erro e o selo "N erros", na
//! aparência escolhida nas Configurações.

use focus_text::{Located, Rect};
use grammar_core::Issue;

use crate::settings::{LineStyle, MarkStyle, UnderlineStyles};

/// Tamanho do selo em pixels lógicos.
const BADGE_SIZE: (i32, i32) = (92, 28);
/// Distância do selo à borda do campo.
const BADGE_MARGIN: i32 = 6;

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
pub fn draw(located: &Located, issues: &[Issue], styles: &UnderlineStyles) -> Option<Drawing> {
    let window = located.window.as_ref()?;
    let mut command = format!("marcar {window}");
    let badge = issues.first().and_then(|first| {
        let rect = badge_rect(located.field, located.window_size?)?;
        let color = argb(&styles.get(first.category).color, 100);
        command.push_str(&format!(
            " selo:{},{},{},{},{},{color}",
            rect.left,
            rect.top,
            rect.width,
            rect.height,
            issues.len()
        ));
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

/// Lugar do selo: dentro do campo, embaixo à direita; num campo baixo demais
/// (uma linha só), logo à direita dele. Sempre dentro da janela.
fn badge_rect(field: Rect, (window_w, window_h): (i32, i32)) -> Option<Rect> {
    // O campo pode passar da janela (uma página comprida): vale a parte à vista.
    let left = field.left.max(0);
    let top = field.top.max(0);
    let right = (field.left + field.width).min(window_w);
    let bottom = (field.top + field.height).min(window_h);
    if right <= left || bottom <= top {
        return None;
    }
    let (w, h) = BADGE_SIZE;
    let (x, y) = if bottom - top >= h * 2 {
        (right - w - BADGE_MARGIN, bottom - h - BADGE_MARGIN)
    } else {
        (right + BADGE_MARGIN, top + (bottom - top - h) / 2)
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
        };
        let mut styles = UnderlineStyles::default();
        styles.grammar.line = LineStyle::Wavy;
        styles.grammar.background = false;
        let issues = [
            issue(Category::Spelling),
            issue(Category::Grammar),
            issue(Category::Style),
        ];
        let drawing = draw(&located, &issues, &styles).unwrap();
        assert_eq!(
            drawing.command,
            "marcar 0xabc selo:212,216,92,28,3,ffe53935 \
             12,60,40,18,0,straight,3,e6e53935,26e53935 \
             290,60,20,18,1,wavy,3,e6ef8f00,00ef8f00 \
             10,80,20,18,1,wavy,3,e6ef8f00,00ef8f00"
        );
        assert_eq!(drawing.marked, 2);
        assert_eq!(drawing.badge, Some(r(212, 216, 92, 28)));
    }

    #[test]
    fn badge_sits_inside_tall_fields_and_beside_short_ones() {
        let window = (1000, 800);
        assert_eq!(
            badge_rect(r(100, 100, 600, 400), window),
            Some(r(602, 466, 92, 28))
        );
        // Uma linha: à direita, centrado na altura.
        assert_eq!(
            badge_rect(r(100, 100, 300, 30), window),
            Some(r(406, 101, 92, 28))
        );
        // Sem espaço à direita: fica dentro da janela.
        assert_eq!(
            badge_rect(r(500, 100, 480, 30), window),
            Some(r(908, 101, 92, 28))
        );
        // Campo que passa do fim da janela.
        assert_eq!(
            badge_rect(r(0, 100, 1000, 3000), window),
            Some(r(902, 766, 92, 28))
        );
        assert_eq!(badge_rect(r(0, 900, 1000, 100), window), None);
    }
}
