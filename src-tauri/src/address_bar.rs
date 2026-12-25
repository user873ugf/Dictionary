//! A barra de endereço do Chromium (e do Brave) informa o texto, mas não a
//! posição das palavras. Aqui elas são calculadas: o texto é medido na mesma
//! fonte, a partir do começo do campo.

use std::sync::mpsc::channel;
use std::time::Duration;

use focus_text::{Located, Rect};
use gtk::pango;
use gtk::pango::prelude::FontMapExt;
use gtk::prelude::GtkSettingsExt;
use tauri::AppHandle;

/// Tamanho da letra na barra, em pixels lógicos. É fixo no Chromium.
const FONT_SIZE: i32 = 14;
const FALLBACK_FONT: &str = "sans-serif";

/// Fonte da interface no sistema, que é a que o Chromium usa na barra.
/// Bloqueante: chame fora da thread da interface.
pub fn ui_font(app: &AppHandle) -> String {
    let (tx, rx) = channel();
    let asked = app.run_on_main_thread(move || {
        let font = gtk::Settings::default().and_then(|s| s.gtk_font_name());
        let _ = tx.send(font.map(|f| f.to_string()));
    });
    asked
        .ok()
        .and_then(|()| rx.recv_timeout(Duration::from_secs(2)).ok())
        .flatten()
        .unwrap_or_else(|| FALLBACK_FONT.into())
}

/// Completa `located` com a posição calculada de cada trecho (início e tamanho
/// em UTF-16). Um texto mais comprido que a barra rola dentro dela, e aí não há
/// como saber: fica sem marcas, só com o selo.
pub fn place(
    mut located: Located,
    text: &str,
    spans: &[(usize, usize)],
    font: impl FnOnce() -> String,
) -> Located {
    let field = located.field;
    if !located.address_bar || located.positions || field.is_empty() {
        return located;
    }
    let context = pangocairo::FontMap::default().create_context();
    let layout = pango::Layout::new(&context);
    let mut description = pango::FontDescription::from_string(&font());
    description.set_absolute_size(f64::from(FONT_SIZE * pango::SCALE));
    layout.set_font_description(Some(&description));
    layout.set_single_paragraph_mode(true);
    layout.set_text(text);

    let (width, height) = layout.pixel_size();
    let top = field.top + (field.height - height) / 2;
    located.text = Some(Rect {
        left: field.left,
        top,
        width,
        height,
    });
    if width > field.width {
        return located;
    }
    located.rects = spans
        .iter()
        .map(|&(offset, length)| {
            let x = |units| layout.index_to_pos(byte_of_utf16(text, units)).x();
            let (a, b) = (x(offset), x(offset + length));
            let left = pango::units_to_double(a.min(b)).round() as i32;
            let right = pango::units_to_double(a.max(b)).round() as i32;
            Vec::from_iter((right > left).then_some(Rect {
                left: field.left + left,
                top,
                width: right - left,
                height,
            }))
        })
        .collect();
    located.positions = true;
    located
}

fn byte_of_utf16(text: &str, units: usize) -> i32 {
    let mut seen = 0;
    let byte = text
        .char_indices()
        .find(|(_, c)| {
            let found = seen >= units;
            seen += c.len_utf16();
            found
        })
        .map_or(text.len(), |(i, _)| i);
    i32::try_from(byte).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(width: i32) -> Located {
        Located {
            window: Some("0x1".into()),
            window_at: Some((0, 0)),
            window_size: Some((1280, 700)),
            field: Rect {
                left: 173,
                top: 53,
                width,
                height: 24,
            },
            positions: false,
            rects: vec![vec![]; 2],
            text: None,
            address_bar: true,
        }
    }

    #[test]
    fn words_are_placed_in_order_inside_the_bar() {
        let text = "é fasso 😀 tezte";
        let placed = place(bar(900), text, &[(2, 5), (11, 5)], || "sans-serif".into());
        assert!(placed.positions);
        let (first, second) = (placed.rects[0][0], placed.rects[1][0]);
        let whole = placed.text.unwrap();
        assert!(first.left > 173 && first.width > 0);
        assert!(second.left > first.left + first.width);
        assert_eq!(second.left + second.width, whole.left + whole.width);
        assert!(first.top >= 53 && first.top + first.height <= 77);
    }

    #[test]
    fn text_that_scrolls_and_other_fields_have_no_guess() {
        let spans = [(0, 2), (3, 5)];
        let long = place(bar(20), "eu fasso", &spans, || "sans-serif".into());
        assert!(!long.positions && long.rects.iter().all(Vec::is_empty));
        let mut page = bar(900);
        page.address_bar = false;
        assert_eq!(
            place(page.clone(), "eu fasso", &spans, || unreachable!()),
            page
        );
    }
}
