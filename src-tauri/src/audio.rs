//! Áudio de pronúncia (fase 6).
//!
//! Os pacotes guardam a URL do áudio no Wikimedia Commons. Na primeira vez
//! que uma pronúncia é tocada, o arquivo é baixado e guardado na pasta de
//! cache do app (`~/.cache/io.github.user873ugf.dicionario/audio`); daí em
//! diante toca sem internet. Sem áudio (ou sem internet na primeira vez), quem
//! fala é a voz do sistema, pelo Speech Dispatcher (`spd-say`): o WebKitGTK não
//! traz voz própria.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use tauri::ipc::Response;
use tauri::{AppHandle, Manager};

/// Só baixa do servidor de arquivos do Wikimedia.
const ALLOWED_PREFIX: &str = "https://upload.wikimedia.org/";

/// Áudios de pronúncia têm poucos KB; o limite evita baixar algo errado.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Nome do arquivo no cache a partir da URL: o caminho depois do domínio,
/// só com letras, números, `.`, `-` e `_`.
/// `.../commons/transcoded/a/ab/En-us-go.ogg/En-us-go.ogg.mp3` vira
/// `wikipedia_commons_transcoded_a_ab_En-us-go.ogg_En-us-go.ogg.mp3`.
pub fn cache_name(url: &str) -> Option<String> {
    let path = url.strip_prefix(ALLOWED_PREFIX)?;
    let path = path.split(['?', '#']).next()?;
    if path.is_empty() || path.contains("..") {
        return None;
    }
    let name: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    // Nomes de arquivo muito longos falham no sistema de arquivos; guarda o fim, que tem a extensão.
    let start = name.len().saturating_sub(180);
    Some(name[start..].to_string())
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let agent = ureq::Agent::config_builder()
        .user_agent(concat!("dicionario/", env!("CARGO_PKG_VERSION")))
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .new_agent();
    let response = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn fetch(dir: &Path, url: &str) -> Result<Vec<u8>, String> {
    let name = cache_name(url).ok_or("Endereço de áudio não aceito.")?;
    let path = dir.join(name);
    if let Ok(bytes) = fs::read(&path)
        && !bytes.is_empty()
    {
        return Ok(bytes);
    }
    let bytes = download(url).map_err(|e| format!("Não foi possível baixar o áudio: {e}"))?;
    // Se não der para gravar, toca assim mesmo.
    if fs::create_dir_all(dir).is_ok() {
        let tmp = path.with_extension("part");
        if fs::write(&tmp, &bytes).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
    Ok(bytes)
}

fn cache_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_cache_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("dicionario"))
        .join("audio")
}

/// Devolve os bytes do áudio (do cache ou baixado agora).
#[tauri::command]
pub async fn pronunciation_audio(app: AppHandle, url: String) -> Result<Response, String> {
    let dir = cache_dir(&app);
    let bytes = tauri::async_runtime::spawn_blocking(move || fetch(&dir, &url))
        .await
        .map_err(|e| e.to_string())??;
    Ok(Response::new(bytes))
}

/// Maior texto lido em voz alta (uma palavra ou uma frase).
const MAX_SPOKEN: usize = 500;

fn say(text: &str, language: &str) -> Result<(), String> {
    let text: String = text.chars().take(MAX_SPOKEN).collect();
    let output = Command::new("spd-say")
        .args(["--wait", "--language", language, "--", &text])
        .output()
        .map_err(|_| {
            "Para ouvir a voz do sistema, instale: sudo pacman -S speech-dispatcher espeak-ng"
                .to_string()
        })?;
    if output.status.success() {
        Ok(())
    } else {
        Err("A voz do sistema não respondeu (Speech Dispatcher).".into())
    }
}

/// Fala com a voz do sistema. Volta quando termina.
#[tauri::command]
pub async fn speak_text(text: String, language: String) -> Result<(), String> {
    let language = match language.as_str() {
        "en" => "en-US",
        _ => "pt-BR",
    };
    tauri::async_runtime::spawn_blocking(move || say(&text, language))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_names_come_from_the_url_path() {
        assert_eq!(
            cache_name(
                "https://upload.wikimedia.org/wikipedia/commons/transcoded/a/ab/En-us-go.ogg/En-us-go.ogg.mp3"
            )
            .as_deref(),
            Some("wikipedia_commons_transcoded_a_ab_En-us-go.ogg_En-us-go.ogg.mp3")
        );
        assert_eq!(
            cache_name("https://upload.wikimedia.org/wikipedia/commons/1/1f/Pt-br_fazer.ogg?x=1")
                .as_deref(),
            Some("wikipedia_commons_1_1f_Pt-br_fazer.ogg")
        );
    }

    #[test]
    fn other_hosts_and_odd_paths_are_refused() {
        assert_eq!(cache_name("https://example.com/a.mp3"), None);
        assert_eq!(cache_name("http://upload.wikimedia.org/a.mp3"), None);
        assert_eq!(cache_name("https://upload.wikimedia.org/"), None);
        assert_eq!(cache_name("https://upload.wikimedia.org/../x"), None);
    }

    #[test]
    fn long_names_keep_the_extension() {
        let url = format!("{ALLOWED_PREFIX}{}/x.mp3", "a".repeat(400));
        let name = cache_name(&url).unwrap();
        assert!(name.len() <= 180);
        assert!(name.ends_with("x.mp3"));
    }

    #[test]
    fn cached_files_are_read_without_network() {
        let dir = std::env::temp_dir().join(format!("dicionario-audio-{}", std::process::id()));
        let url = "https://upload.wikimedia.org/wikipedia/commons/1/1f/Teste.mp3";
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(cache_name(url).unwrap()), b"ID3").unwrap();
        assert_eq!(fetch(&dir, url).unwrap(), b"ID3");
        assert!(fetch(&dir, "https://example.com/x.mp3").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
