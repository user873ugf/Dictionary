//! Arquivos da aba Traduzir: ler o texto de um `.txt`, `.docx` ou `.pdf`
//! solto na janela (ou escolhido no seletor) e salvar a tradução.

use std::path::{Path, PathBuf};

use doc_text::Format;
use serde::Serialize;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Manager};

/// Cabeçalho com o nome do arquivo (codificado com `encodeURIComponent`).
const NAME_HEADER: &str = "x-file-name";

#[derive(Debug, Serialize)]
pub struct Document {
    pub name: String,
    pub format: Format,
    pub text: String,
}

/// Desfaz o `encodeURIComponent` do JavaScript.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Recebe os bytes do arquivo no corpo da chamada (sem passar por JSON) e
/// devolve o texto.
#[tauri::command]
pub async fn read_document(request: Request<'_>) -> Result<Document, String> {
    let name = request
        .headers()
        .get(NAME_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .unwrap_or_default();
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("o arquivo não chegou ao app".into());
    };
    let bytes = bytes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        doc_text::extract(&name, &bytes)
            .map(|(format, text)| Document { name, format, text })
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// "relatório.pdf" → "relatório (inglês).txt".
fn output_name(source_name: &str, target_label: &str) -> String {
    // Feito à mão (e não com `Path::file_stem`): no Windows ":" no nome
    // mudaria o resultado.
    let base = source_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(source_name);
    let stem = match base.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => base,
    };
    let stem = if stem.trim().is_empty() {
        "tradução"
    } else {
        stem
    };
    let clean: String = stem
        .chars()
        .map(|c| {
            if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    format!("{clean} ({target_label}).txt")
}

/// Um caminho livre em `dir`: "x.txt", "x (2).txt", "x (3).txt"...
pub(crate) fn free_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, "txt"));
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Salva a tradução como `.txt` (UTF-8 com BOM, para o Bloco de Notas) na
/// pasta Downloads e devolve o caminho.
#[tauri::command]
pub fn save_translation(
    app: AppHandle,
    source_name: String,
    target_label: String,
    text: String,
) -> Result<String, String> {
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .map_err(|e| format!("não achei a pasta Downloads: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = free_path(&dir, &output_name(&source_name, &target_label));
    let body = format!(
        "\u{feff}{}",
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    );
    std::fs::write(&path, body).map_err(|e| format!("não consegui salvar: {e}"))?;
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_file_names() {
        assert_eq!(
            percent_decode("Relat%C3%B3rio%20final.pdf"),
            "Relatório final.pdf"
        );
        assert_eq!(percent_decode("100%.txt"), "100%.txt");
        assert_eq!(percent_decode("a%2"), "a%2");
    }

    #[test]
    fn output_names() {
        assert_eq!(
            output_name("relatório.pdf", "inglês"),
            "relatório (inglês).txt"
        );
        assert_eq!(
            output_name("a:b?.docx", "português"),
            "a_b_ (português).txt"
        );
        assert_eq!(output_name("", "inglês"), "tradução (inglês).txt");
    }

    #[test]
    fn free_path_does_not_overwrite() {
        let dir = std::env::temp_dir().join(format!("dicionario-docs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            free_path(&dir, "x (inglês).txt"),
            dir.join("x (inglês).txt")
        );
        std::fs::write(dir.join("x (inglês).txt"), "a").unwrap();
        assert_eq!(
            free_path(&dir, "x (inglês).txt"),
            dir.join("x (inglês) (2).txt")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
