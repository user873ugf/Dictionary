//! Desenho das marcas do corretor numa imagem BGRA pré-multiplicada, para a
//! janela em camadas do Windows (`UpdateLayeredWindow`). Sem dependência do
//! sistema: dá para testar em qualquer lugar.

use crate::Rect;

/// Traço da linha sob o erro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Straight,
    Wavy,
    Dotted,
    Dashed,
    Double,
    None,
}

/// Aparência de uma marca, já em pixels físicos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaintStyle {
    /// Cor em RGB.
    pub color: [u8; 3],
    pub line: LineKind,
    /// Espessura da linha em pixels físicos (pelo menos 1).
    pub thickness: u32,
    /// Opacidade da linha, de 0 a 255.
    pub line_alpha: u8,
    /// Opacidade do fundo atrás da palavra (0 = sem fundo).
    pub background_alpha: u8,
}

/// Um trecho marcado: os retângulos (relativos à imagem) e o estilo.
#[derive(Debug, Clone, PartialEq)]
pub struct PaintMark {
    pub rects: Vec<Rect>,
    pub style: PaintStyle,
}

/// Imagem BGRA pré-multiplicada, linha a linha de cima para baixo.
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Canvas {
        Canvas {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
        }
    }

    /// Mistura a cor `rgb` com opacidade `alpha` (0 a 1) sobre o pixel.
    fn blend(&mut self, x: i32, y: i32, rgb: [u8; 3], alpha: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 || alpha <= 0.0 {
            return;
        }
        let a = alpha.min(1.0);
        let i = (y as usize * self.width as usize + x as usize) * 4;
        let px = &mut self.pixels[i..i + 4];
        let keep = 1.0 - a;
        // BGRA: a cor entra multiplicada pela opacidade.
        let src = [rgb[2], rgb[1], rgb[0]];
        for c in 0..3 {
            px[c] = (src[c] as f32 * a + px[c] as f32 * keep).round() as u8;
        }
        px[3] = (255.0 * a + px[3] as f32 * keep).round() as u8;
    }

    fn fill(&mut self, left: i32, top: i32, width: i32, height: i32, rgb: [u8; 3], alpha: f32) {
        for y in top..top + height {
            for x in left..left + width {
                self.blend(x, y, rgb, alpha);
            }
        }
    }

    /// Opacidade do pixel (para os testes).
    pub fn alpha_at(&self, x: u32, y: u32) -> u8 {
        self.pixels[(y as usize * self.width as usize + x as usize) * 4 + 3]
    }
}

/// Folga necessária abaixo do texto para a linha mais grossa.
pub fn line_room(style: &PaintStyle) -> i32 {
    let t = style.thickness.max(1) as i32;
    match style.line {
        LineKind::Wavy => 2 * (t + 1) + t,
        LineKind::Double => 3 * t,
        LineKind::None => 0,
        _ => t,
    }
}

/// Desenha as marcas numa imagem do tamanho da janela.
pub fn paint(width: u32, height: u32, marks: &[PaintMark]) -> Canvas {
    let mut canvas = Canvas::new(width, height);
    for mark in marks {
        let s = mark.style;
        for r in &mark.rects {
            if r.width <= 0 || r.height <= 0 {
                continue;
            }
            if s.background_alpha > 0 {
                canvas.fill(
                    r.left,
                    r.top,
                    r.width,
                    r.height,
                    s.color,
                    s.background_alpha as f32 / 255.0,
                );
            }
            draw_line(&mut canvas, *r, &s);
        }
    }
    canvas
}

fn draw_line(canvas: &mut Canvas, r: Rect, s: &PaintStyle) {
    let t = s.thickness.max(1) as i32;
    let a = s.line_alpha as f32 / 255.0;
    if a <= 0.0 {
        return;
    }
    // A linha fica logo abaixo da palavra, como o sublinhado do Word.
    let top = r.top + r.height;
    match s.line {
        LineKind::None => {}
        LineKind::Straight => canvas.fill(r.left, top, r.width, t, s.color, a),
        LineKind::Dashed | LineKind::Dotted => {
            let (on, off) = if s.line == LineKind::Dashed {
                (3 * t, 2 * t)
            } else {
                (t, t)
            };
            let mut x = r.left;
            while x < r.left + r.width {
                let w = on.min(r.left + r.width - x);
                canvas.fill(x, top, w, t, s.color, a);
                x += on + off;
            }
        }
        LineKind::Double => {
            canvas.fill(r.left, top, r.width, t, s.color, a);
            canvas.fill(r.left, top + 2 * t, r.width, t, s.color, a);
        }
        LineKind::Wavy => {
            // Senoide com bordas suavizadas: amplitude e período crescem com
            // a espessura.
            let amp = (t + 1) as f32;
            let period = (4 * t).max(4) as f32;
            let mid = top as f32 + amp + t as f32 / 2.0;
            let half = t as f32 / 2.0;
            for x in r.left..r.left + r.width {
                let phase = (x - r.left) as f32 / period * std::f32::consts::TAU;
                let center = mid - amp * phase.sin();
                let y0 = (center - half - 1.0).floor() as i32;
                let y1 = (center + half + 1.0).ceil() as i32;
                for y in y0..=y1 {
                    let d = (y as f32 + 0.5 - center).abs();
                    let coverage = (half + 0.5 - d).clamp(0.0, 1.0);
                    canvas.blend(x, y, s.color, a * coverage);
                }
            }
        }
    }
}

/// `#e53935` → `[229, 57, 53]` (vermelho se a cor for inválida).
pub fn parse_hex(color: &str) -> [u8; 3] {
    let hex = color.trim().trim_start_matches('#');
    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("x"), 16);
    match (hex.len(), channel(0), channel(2), channel(4)) {
        (6, Ok(r), Ok(g), Ok(b)) => [r, g, b],
        _ => [0xe5, 0x39, 0x35],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(line: LineKind) -> PaintStyle {
        PaintStyle {
            color: [255, 0, 0],
            line,
            thickness: 2,
            line_alpha: 255,
            background_alpha: 0,
        }
    }

    fn word() -> Rect {
        Rect {
            left: 10,
            top: 5,
            width: 40,
            height: 16,
        }
    }

    fn mark(s: PaintStyle) -> Vec<PaintMark> {
        vec![PaintMark {
            rects: vec![word()],
            style: s,
        }]
    }

    #[test]
    fn straight_line_sits_under_the_word() {
        let c = paint(80, 40, &mark(style(LineKind::Straight)));
        // Pixel BGRA pré-multiplicado: vermelho puro opaco.
        let i = (21 * 80 + 20) * 4;
        assert_eq!(&c.pixels[i..i + 4], &[0, 0, 255, 255]);
        assert_eq!(c.alpha_at(20, 22), 255);
        assert_eq!(c.alpha_at(20, 23), 0);
        // Nada sobre a palavra (sem fundo) nem fora dela.
        assert_eq!(c.alpha_at(20, 10), 0);
        assert_eq!(c.alpha_at(55, 21), 0);
    }

    #[test]
    fn background_is_translucent_and_premultiplied() {
        let mut s = style(LineKind::None);
        s.background_alpha = 51;
        let c = paint(80, 40, &mark(s));
        let i = (10 * 80 + 20) * 4;
        assert_eq!(&c.pixels[i..i + 4], &[0, 0, 51, 51]);
    }

    #[test]
    fn dashed_and_dotted_have_gaps() {
        let c = paint(80, 40, &mark(style(LineKind::Dashed)));
        // Traço de 6 px, intervalo de 4 px.
        assert_eq!(c.alpha_at(10, 21), 255);
        assert_eq!(c.alpha_at(15, 21), 255);
        assert_eq!(c.alpha_at(17, 21), 0);
        let c = paint(80, 40, &mark(style(LineKind::Dotted)));
        assert_eq!(c.alpha_at(10, 21), 255);
        assert_eq!(c.alpha_at(12, 21), 0);
        assert_eq!(c.alpha_at(14, 21), 255);
    }

    #[test]
    fn double_has_two_lines() {
        let c = paint(80, 40, &mark(style(LineKind::Double)));
        assert_eq!(c.alpha_at(20, 21), 255);
        assert_eq!(c.alpha_at(20, 23), 0);
        assert_eq!(c.alpha_at(20, 25), 255);
    }

    #[test]
    fn wavy_moves_up_and_down_inside_its_room() {
        let s = style(LineKind::Wavy);
        let c = paint(80, 40, &mark(s));
        let top = 21;
        let rows = |x: u32| -> Vec<u32> {
            (0..40)
                .filter(|&y| c.alpha_at(x, y) > 128)
                .collect::<Vec<_>>()
        };
        // Um quarto de período (2 px) depois do começo, a onda está no alto;
        // três quartos (6 px), embaixo.
        let high = rows(12);
        let low = rows(16);
        assert!(high.iter().max() < low.iter().min());
        let room = line_room(&s) as u32;
        assert!(low.iter().all(|&y| y >= top && y < top + room));
        assert!(high.iter().all(|&y| y >= top));
    }

    #[test]
    fn marks_outside_the_canvas_are_clipped() {
        let mut s = style(LineKind::Straight);
        s.background_alpha = 255;
        let marks = vec![PaintMark {
            rects: vec![Rect {
                left: -10,
                top: 30,
                width: 200,
                height: 20,
            }],
            style: s,
        }];
        let c = paint(50, 40, &marks);
        assert_eq!(c.alpha_at(0, 39), 255);
    }

    #[test]
    fn parses_colors() {
        assert_eq!(parse_hex("#1e88e5"), [0x1e, 0x88, 0xe5]);
        assert_eq!(parse_hex("red"), [0xe5, 0x39, 0x35]);
    }
}
