//! Texto de um arquivo para a aba Traduzir: `.txt` (e outros formatos de
//! texto puro), `.docx` e `.pdf`.
//!
//! - Texto puro: UTF-8 ou UTF-16 (pelo BOM); sem BOM e sem ser UTF-8
//!   válido, é lido como Windows-1252, o padrão do Bloco de Notas antigo.
//! - `.docx`: o texto dos parágrafos de `word/document.xml`, um por linha.
//! - `.pdf`: o texto das páginas pelo `pdf-extract`. As linhas quebradas no
//!   meio de uma frase são juntadas (e as palavras hifenizadas no fim da
//!   linha, refeitas), para o tradutor receber frases inteiras. PDF só com
//!   imagens (digitalizado) não tem texto: devolve [`Error::NoText`].

use std::io::{Cursor, Read};

use quick_xml::Reader;
use quick_xml::events::Event;

/// Maior arquivo aceito.
pub const MAX_BYTES: usize = 50 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Text,
    Docx,
    Pdf,
}

/// Extensões lidas como texto puro.
pub const TEXT_EXTENSIONS: &[&str] = &["txt", "md", "markdown", "srt", "vtt", "csv", "tsv", "log"];

/// Todas as extensões aceitas, para o seletor de arquivos.
pub fn accepted_extensions() -> Vec<&'static str> {
    let mut all = TEXT_EXTENSIONS.to_vec();
    all.extend(["docx", "pdf"]);
    all
}

impl Format {
    /// Formato pelo nome do arquivo (extensão).
    pub fn from_name(name: &str) -> Option<Format> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "docx" => Some(Format::Docx),
            "pdf" => Some(Format::Pdf),
            e if TEXT_EXTENSIONS.contains(&e) => Some(Format::Text),
            _ => None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "formato não aceito: {0}. Use .txt, .docx ou .pdf (o .doc antigo do Word precisa ser salvo como .docx)"
    )]
    Unsupported(String),
    #[error("arquivo grande demais ({0} MB); o limite é 50 MB")]
    TooLarge(usize),
    #[error(
        "o arquivo não tem texto para traduzir (um PDF digitalizado é só imagem e precisaria de OCR)"
    )]
    NoText,
    #[error("não consegui ler o arquivo: {0}")]
    Corrupt(String),
}

/// Lê o texto de `bytes`, decidindo o formato pelo nome do arquivo.
pub fn extract(name: &str, bytes: &[u8]) -> Result<(Format, String), Error> {
    let format = Format::from_name(name).ok_or_else(|| {
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| format!(".{e}"))
            .unwrap_or_else(|| "sem extensão".into());
        Error::Unsupported(ext)
    })?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge(bytes.len() / (1024 * 1024)));
    }
    let text = match format {
        Format::Text => decode_text(bytes),
        Format::Docx => docx_text(bytes)?,
        Format::Pdf => pdf_text(bytes)?,
    };
    let text = tidy(&text);
    if text.trim().is_empty() {
        return Err(Error::NoText);
    }
    Ok((format, text))
}

/// Texto puro: BOM de UTF-8/UTF-16, UTF-8 válido ou Windows-1252.
pub fn decode_text(bytes: &[u8]) -> String {
    if let Some((enc, bom)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc
            .decode_without_bom_handling(&bytes[bom..])
            .0
            .into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// Os parágrafos de um `.docx`, um por linha. Tabulações e quebras de
/// linha manuais são mantidas; texto apagado no controle de alterações, não.
pub fn docx_text(bytes: &[u8]) -> Result<String, Error> {
    let corrupt = |e: &dyn std::fmt::Display| Error::Corrupt(e.to_string());
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| corrupt(&e))?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .map_err(|_| Error::Corrupt("não é um documento do Word (.docx)".into()))?
        .read_to_string(&mut xml)
        .map_err(|e| corrupt(&e))?;

    let mut reader = Reader::from_str(&xml);
    let mut out = String::new();
    let mut in_text = false;
    loop {
        match reader.read_event().map_err(|e| corrupt(&e))? {
            Event::Start(e) => match e.name().as_ref() {
                b"w:t" => in_text = true,
                b"w:tab" => out.push('\t'),
                b"w:br" | b"w:cr" => out.push('\n'),
                _ => {}
            },
            Event::Empty(e) => match e.name().as_ref() {
                b"w:tab" => out.push('\t'),
                b"w:br" | b"w:cr" => out.push('\n'),
                _ => {}
            },
            Event::Text(t) if in_text => {
                out.push_str(&t.unescape().map_err(|e| corrupt(&e))?);
            }
            Event::End(e) => match e.name().as_ref() {
                b"w:t" => in_text = false,
                b"w:p" => out.push('\n'),
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

/// O texto de um PDF, com as linhas de cada parágrafo juntadas.
pub fn pdf_text(bytes: &[u8]) -> Result<String, Error> {
    // O pdf-extract às vezes entra em pânico com fontes ou estruturas que
    // não conhece; isso não pode derrubar o app.
    let result = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes));
    match result {
        Ok(Ok(text)) => Ok(join_wrapped_lines(&text)),
        Ok(Err(e)) => Err(Error::Corrupt(e.to_string())),
        Err(_) => Err(Error::Corrupt(
            "o PDF usa algo que o leitor não entende; tente copiar o texto e colar".into(),
        )),
    }
}

/// Junta as linhas quebradas no meio de uma frase (PDF quebra cada linha):
/// a próxima linha começa com minúscula ou a atual termina em vírgula ou
/// hífen. "transla-" + "tion" vira "translation". Linhas em branco
/// (parágrafos) ficam.
pub fn join_wrapped_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    for (i, line) in lines.iter().enumerate() {
        out.push_str(line);
        let Some(next) = lines.get(i + 1) else {
            break;
        };
        let next = next.trim_start();
        let first = next.chars().next();
        let continues = !line.trim().is_empty()
            && first.is_some()
            && (first.is_some_and(|c| c.is_lowercase())
                || line.ends_with(',')
                || line.ends_with('-'));
        if !continues {
            out.push('\n');
        } else if line.ends_with('-')
            && line[..line.len() - 1]
                .chars()
                .last()
                .is_some_and(char::is_alphabetic)
            && first.is_some_and(|c| c.is_lowercase())
        {
            // Hifenização no fim da linha: tira o hífen e cola.
            out.pop();
        } else {
            out.push(' ');
        }
    }
    out
}

/// Normaliza quebras de linha, tira espaços no fim das linhas e deixa no
/// máximo uma linha em branco seguida.
pub fn tidy(text: &str) -> String {
    let text = text
        .replace("\r\n", "\n")
        .replace(['\r', '\u{c}'], "\n")
        .replace('\u{a0}', " ");
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        blank = 0;
        out.push_str(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn format_from_name() {
        assert_eq!(Format::from_name("Relatório.PDF"), Some(Format::Pdf));
        assert_eq!(Format::from_name("a.b.docx"), Some(Format::Docx));
        assert_eq!(Format::from_name("legendas.srt"), Some(Format::Text));
        assert_eq!(Format::from_name("velho.doc"), None);
        assert_eq!(Format::from_name("sem-extensao"), None);
    }

    #[test]
    fn unsupported_and_empty_files() {
        assert!(matches!(
            extract("velho.doc", b"x"),
            Err(Error::Unsupported(e)) if e == ".doc"
        ));
        assert!(matches!(
            extract("vazio.txt", b"  \n\n "),
            Err(Error::NoText)
        ));
    }

    #[test]
    fn decodes_utf8_utf16_and_windows_1252() {
        assert_eq!(decode_text("ação".as_bytes()), "ação");
        assert_eq!(decode_text(b"\xEF\xBB\xBFa\xC3\xA7\xC3\xA3o"), "ação");
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("ação".encode_utf16().flat_map(|u| u.to_le_bytes()))
            .collect();
        assert_eq!(decode_text(&utf16), "ação");
        // "ação" no Windows-1252 (Bloco de Notas antigo).
        assert_eq!(decode_text(b"a\xE7\xE3o"), "ação");
    }

    fn docx(document_xml: &str) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("[Content_Types].xml", opts).unwrap();
            zip.write_all(b"<Types/>").unwrap();
            zip.start_file("word/document.xml", opts).unwrap();
            zip.write_all(document_xml.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn reads_docx_paragraphs() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>I went </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>home</w:t></w:r><w:r><w:t xml:space="preserve"> early &amp; slept.</w:t></w:r></w:p>
    <w:p></w:p>
    <w:p><w:r><w:t>Nome:</w:t><w:tab/><w:t>Ana</w:t><w:br/><w:t>Linha 2</w:t></w:r><w:del><w:r><w:delText>apagado</w:delText></w:r></w:del></w:p>
  </w:body>
</w:document>"#;
        let (format, text) = extract("carta.docx", &docx(xml)).unwrap();
        assert_eq!(format, Format::Docx);
        assert_eq!(text, "I went home early & slept.\n\nNome:\tAna\nLinha 2");
    }

    #[test]
    fn rejects_a_zip_that_is_not_docx() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            zip.start_file("x.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"x").unwrap();
            zip.finish().unwrap();
        }
        assert!(matches!(
            extract("x.docx", &buf.into_inner()),
            Err(Error::Corrupt(_))
        ));
        assert!(matches!(
            extract("x.docx", b"not a zip"),
            Err(Error::Corrupt(_))
        ));
    }

    #[test]
    fn joins_lines_wrapped_by_the_pdf() {
        let text = "The quick brown fox jumps over the\nlazy dog, and then trans-\nlates everything,\nQuickly.\nTitle\nNext paragraph.\n\nAnother one.";
        assert_eq!(
            join_wrapped_lines(text),
            "The quick brown fox jumps over the lazy dog, and then translates everything, Quickly.\nTitle\nNext paragraph.\n\nAnother one."
        );
        // Hífen de verdade ("bem-") seguido de maiúscula fica.
        assert_eq!(join_wrapped_lines("guarda-\nChuva"), "guarda- Chuva");
    }

    #[test]
    fn broken_pdf_is_an_error_not_a_crash() {
        assert!(matches!(
            extract("x.pdf", b"%PDF-1.4\nlixo"),
            Err(Error::Corrupt(_))
        ));
    }

    #[test]
    fn tidy_collapses_blank_lines() {
        assert_eq!(tidy("a \r\n\r\n\r\n\u{c}b\u{a0}c\n"), "a\n\nb c");
    }
}
