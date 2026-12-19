//! Download com um servidor HTTP local de mentira (sem internet).

use builder::sources::{Source, download_from, dump_path, existing, existing_at, fetch};
use dict_core::Language;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

/// Servidor mínimo: `/sumiu` dá 404, `/dump` devolve `body`. Registra as
/// requisições (método + caminho).
fn serve(body: &'static [u8]) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log = Arc::new(Mutex::new(Vec::new()));
    let log2 = log.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap() == 0 || h == "\r\n" {
                    break;
                }
            }
            let mut parts = request.split_whitespace();
            let method = parts.next().unwrap_or("").to_string();
            let path = parts.next().unwrap_or("").to_string();
            log2.lock().unwrap().push(format!("{method} {path}"));
            if path == "/dump" {
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nLast-Modified: Mon, 14 Dec 2026 03:31:10 GMT\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                if method == "GET" {
                    stream.write_all(body).unwrap();
                }
            } else {
                stream
                    .write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .unwrap();
            }
        }
    });
    (base, log)
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

#[test]
fn falls_back_to_next_source_and_skips_when_already_downloaded() {
    // Sem proxy para o servidor local.
    // SAFETY: o teste não usa threads que leiam o ambiente ao mesmo tempo.
    unsafe {
        std::env::set_var("NO_PROXY", "127.0.0.1");
        std::env::set_var("no_proxy", "127.0.0.1");
    }
    let (base, log) = serve(b"{\"word\":\"casa\",\"lang_code\":\"pt\"}\n");
    let list = [
        Source {
            url: leak(format!("{base}/sumiu")),
            approx_mb: 1,
            whole_edition: false,
        },
        Source {
            url: leak(format!("{base}/dump")),
            approx_mb: 1,
            whole_edition: true,
        },
    ];
    let dir = std::env::temp_dir().join(format!("dicionario-download-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let d = download_from(&dir, Language::Pt, &list, false).unwrap();
    assert_eq!(d.path, dump_path(&dir, Language::Pt));
    assert_eq!(d.url, list[1].url);
    assert_eq!(
        d.last_modified.as_deref(),
        Some("Mon, 14 Dec 2026 03:31:10 GMT")
    );
    assert!(std::fs::read_to_string(&d.path).unwrap().contains("casa"));
    let saved = existing(&dir, Language::Pt).unwrap();
    assert_eq!(saved.url, list[1].url);

    // Segunda vez: só HEAD, sem GET.
    log.lock().unwrap().clear();
    download_from(&dir, Language::Pt, &list, false).unwrap();
    let requests = log.lock().unwrap().clone();
    assert!(
        requests.iter().all(|r| r.starts_with("HEAD")),
        "{requests:?}"
    );

    // Com --force baixa de novo.
    log.lock().unwrap().clear();
    download_from(&dir, Language::Pt, &list, true).unwrap();
    assert!(log.lock().unwrap().iter().any(|r| r == "GET /dump"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fetches_a_corpus_file_by_name_and_reports_missing_ones() {
    // SAFETY: como no teste acima.
    unsafe {
        std::env::set_var("NO_PROXY", "127.0.0.1");
        std::env::set_var("no_proxy", "127.0.0.1");
    }
    let (base, log) = serve(b"1\tpor\tN\xc3\xa3o ouvi nada.\n");
    let dir = std::env::temp_dir().join(format!("dicionario-fetch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let url = format!("{base}/dump");
    let d = fetch(&dir, "tatoeba-por.tsv", &url, false).unwrap();
    assert_eq!(d.path, dir.join("tatoeba-por.tsv"));
    assert!(std::fs::read_to_string(&d.path).unwrap().contains("nada"));
    assert_eq!(existing_at(&d.path).unwrap().url, url);

    log.lock().unwrap().clear();
    fetch(&dir, "tatoeba-por.tsv", &url, false).unwrap();
    assert!(log.lock().unwrap().iter().all(|r| r.starts_with("HEAD")));

    let err = fetch(&dir, "x.tsv", &format!("{base}/sumiu"), false).unwrap_err();
    assert!(err.to_string().contains("404"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
