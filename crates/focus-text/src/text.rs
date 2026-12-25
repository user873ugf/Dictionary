//! Junta o texto de um campo a partir dos elementos dele, na ordem de leitura,
//! e guarda de onde veio cada pedaço, para depois achar a posição na tela.

/// Marca que o AT-SPI põe no texto no lugar de um elemento filho (um parágrafo
/// ou um link do Obsidian, por exemplo). O texto de verdade está no filho.
pub const OBJECT: char = '\u{fffc}';

/// Pedaço do texto do campo que veio de um elemento só. Tudo em caracteres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment<N> {
    /// Onde começa no texto do campo.
    pub start: usize,
    pub len: usize,
    pub node: N,
    /// Onde começa no texto do elemento.
    pub node_start: usize,
}

/// O texto do campo, montado aos poucos.
#[derive(Debug, Clone)]
pub struct Assembly<N> {
    text: String,
    chars: usize,
    segments: Vec<Segment<N>>,
    /// O próximo caractere começa um parágrafo.
    pending_break: bool,
}

impl<N> Default for Assembly<N> {
    fn default() -> Self {
        Assembly {
            text: String::new(),
            chars: 0,
            segments: Vec::new(),
            pending_break: false,
        }
    }
}

impl<N: Clone + PartialEq> Assembly<N> {
    pub fn chars(&self) -> usize {
        self.chars
    }

    pub fn into_parts(self) -> (String, Vec<Segment<N>>) {
        (self.text, self.segments)
    }

    /// Começa ou termina um bloco (parágrafo, item de lista).
    pub fn block_edge(&mut self) {
        self.pending_break = true;
    }

    /// Um caractere que está em `position` no texto do elemento `node`.
    pub fn push(&mut self, node: &N, position: usize, c: char) {
        self.separate();
        let follows = self.segments.last().is_some_and(|s| {
            s.node == *node && s.start + s.len == self.chars && s.node_start + s.len == position
        });
        if follows {
            self.segments.last_mut().expect("há um pedaço").len += 1;
        } else {
            self.segments.push(Segment {
                start: self.chars,
                len: 1,
                node: node.clone(),
                node_start: position,
            });
        }
        self.text.push(c);
        self.chars += 1;
    }

    /// Texto sem posição na tela (um emoji desenhado como imagem).
    pub fn push_unplaced(&mut self, text: &str) {
        self.separate();
        self.text.push_str(text);
        self.chars += text.chars().count();
    }

    fn separate(&mut self) {
        if std::mem::take(&mut self.pending_break)
            && !self.text.is_empty()
            && !self.text.ends_with('\n')
        {
            self.text.push('\n');
            self.chars += 1;
        }
    }
}

/// Trecho dado em unidades UTF-16 (como o corretor o informa), em caracteres.
pub fn chars_of_utf16(text: &str, offset: usize, length: usize) -> (usize, usize) {
    let (mut units, mut chars) = (0, 0);
    let (mut start, mut end) = (None, None);
    for c in text.chars() {
        if units >= offset {
            start.get_or_insert(chars);
        }
        if units >= offset + length {
            end = Some(chars);
            break;
        }
        units += c.len_utf16();
        chars += 1;
    }
    let start = start.unwrap_or(chars);
    (start, end.unwrap_or(chars).max(start))
}

/// Partes de um trecho que ficam cada uma num elemento e numa linha: as
/// palavras dele. Devolve o índice do pedaço e o início e o fim no elemento.
pub fn words_in<N>(
    text: &str,
    segments: &[Segment<N>],
    start: usize,
    end: usize,
) -> Vec<(usize, usize, usize)> {
    let mut out: Vec<(usize, usize, usize)> = Vec::new();
    let mut previous_blank = true;
    let mut current = segments.partition_point(|s| s.start + s.len <= start);
    for (i, c) in text.chars().enumerate().skip(start).take(end - start) {
        while segments.get(current).is_some_and(|s| s.start + s.len <= i) {
            current += 1;
        }
        let Some(s) = segments.get(current).filter(|s| s.start <= i) else {
            previous_blank = true;
            continue;
        };
        if c.is_whitespace() {
            previous_blank = true;
            continue;
        }
        let position = s.node_start + (i - s.start);
        match out.last_mut() {
            Some((segment, _, word_end)) if *segment == current && !previous_blank => {
                *word_end = position + 1;
            }
            _ => out.push((current, position, position + 1)),
        }
        previous_blank = false;
    }
    if out.is_empty() && end > start {
        // Só espaços (um espaço duplicado, por exemplo): o trecho inteiro.
        let segment = segments
            .iter()
            .position(|s| s.start <= start && end <= s.start + s.len);
        if let Some(i) = segment {
            let from = segments[i].node_start + (start - segments[i].start);
            out.push((i, from, from + (end - start)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_all(a: &mut Assembly<u8>, node: u8, from: usize, text: &str) {
        for (i, c) in text.chars().enumerate() {
            a.push(&node, from + i, c);
        }
    }

    /// "Veja o [guia] novo." num parágrafo, com o link noutro elemento, e
    /// outro parágrafo depois.
    fn note() -> (String, Vec<Segment<u8>>) {
        let mut a = Assembly::default();
        a.block_edge();
        push_all(&mut a, 1, 0, "Veja o ");
        push_all(&mut a, 2, 0, "guia");
        push_all(&mut a, 1, 8, " novo.");
        a.block_edge();
        a.block_edge();
        push_all(&mut a, 3, 0, "Fim");
        a.into_parts()
    }

    #[test]
    fn links_stay_in_reading_order() {
        let (text, segments) = note();
        assert_eq!(text, "Veja o guia novo.\nFim");
        let starts: Vec<_> = segments
            .iter()
            .map(|s| (s.node, s.start, s.node_start, s.len))
            .collect();
        assert_eq!(
            starts,
            [(1, 0, 0, 7), (2, 7, 0, 4), (1, 11, 8, 6), (3, 18, 0, 3)]
        );
    }

    #[test]
    fn a_span_is_split_by_word_and_element() {
        let (text, segments) = note();
        // "o guia novo"
        assert_eq!(
            words_in(&text, &segments, 5, 16),
            [(0, 5, 6), (1, 0, 4), (2, 9, 13)]
        );
        // De um parágrafo ao outro.
        assert_eq!(words_in(&text, &segments, 12, 21), [(2, 9, 14), (3, 0, 3)]);
        // Só o espaço.
        assert_eq!(words_in(&text, &segments, 11, 12), [(2, 8, 9)]);
    }

    #[test]
    fn unplaced_text_has_no_position() {
        let mut a = Assembly::default();
        push_all(&mut a, 1, 0, "oi");
        a.push_unplaced("😀");
        push_all(&mut a, 1, 3, "tudo");
        let (text, segments) = a.into_parts();
        assert_eq!(text, "oi😀tudo");
        assert_eq!(words_in(&text, &segments, 2, 3), []);
        assert_eq!(words_in(&text, &segments, 3, 7), [(1, 3, 7)]);
    }

    #[test]
    fn utf16_offsets_become_characters() {
        // O emoji conta 2 em UTF-16 e 1 em caracteres.
        assert_eq!(chars_of_utf16("a😀 fasso", 4, 5), (3, 8));
        assert_eq!(chars_of_utf16("oi", 0, 2), (0, 2));
        assert_eq!(chars_of_utf16("oi", 5, 2), (2, 2));
    }
}
