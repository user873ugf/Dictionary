//! Mostra no terminal o que o leitor vê, para testar um programa novo:
//! `cargo run -p focus-text --example ler -- [segundos]`. Use textos de teste.

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use focus_text::{DEFAULT_EXCLUDED_APPS, Focus, MAX_CHARS, Policy, Reader, Signal, Watcher};

fn main() -> Result<(), String> {
    let seconds = std::env::args().nth(1).and_then(|s| s.parse().ok());
    let end = Instant::now() + Duration::from_secs(seconds.unwrap_or(3600));
    let (tx, rx) = channel();
    let mut reader = Reader::new(tx)?;
    let mut watcher = Watcher::new(Duration::from_millis(500));
    let policy = Policy {
        excluded_apps: DEFAULT_EXCLUDED_APPS
            .iter()
            .map(|s| s.to_string())
            .collect(),
        own_pid: std::process::id(),
        max_chars: MAX_CHARS,
    };
    let mut last = String::new();
    while Instant::now() < end {
        let now = Instant::now();
        let wait = watcher
            .due_at()
            .map_or(Duration::from_secs(2), |t| t.saturating_duration_since(now));
        let got = rx.recv_timeout(wait);
        if std::env::var_os("VER").is_some() {
            eprintln!("{got:?}");
        }
        match got {
            Ok(Signal::Focus(node)) => reader.focused(node),
            Ok(Signal::Text(path)) => {
                if reader.is_field_path(&path) {
                    watcher.touch(Instant::now());
                } else {
                    watcher.nudge(Instant::now());
                }
                continue;
            }
            Ok(Signal::Wake) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Signal::Closed) | Err(RecvTimeoutError::Disconnected) => {
                return Err("a acessibilidade desconectou".into());
            }
        }
        let start = Instant::now();
        let focus = reader.read(&policy)?;
        let took = start.elapsed().as_millis();
        let line = match &focus {
            Focus::Nothing => "nada em foco".to_string(),
            Focus::Skipped { app, reason } => format!(
                "{}: não lido, {}",
                app.as_ref().map_or("?", |a| &a.process),
                reason.describe()
            ),
            Focus::Field(f) => format!("{} ({}): {:?}", f.app.process, f.control, f.text),
        };
        if line != last {
            println!("[{took} ms] {line}");
            last = line;
        }
        let Focus::Field(field) = focus else {
            watcher.forget();
            continue;
        };
        let hash = focus_text::text_hash(&field.text);
        if !watcher.observe(field.key, hash, Instant::now()) {
            continue;
        }
        // Todas as palavras, como se cada uma fosse um erro.
        let mut spans = Vec::new();
        let mut offset = 0;
        for word in field.text.split(char::is_whitespace) {
            let length = word.encode_utf16().count();
            if length > 0 {
                spans.push((offset, length));
            }
            offset += length + 1;
        }
        let start = Instant::now();
        let Some(located) = reader.locate(field.key, &field.text, &spans) else {
            println!("  sem posições");
            continue;
        };
        println!(
            "  {} palavras, {} com posição, {} ms; campo {:?}",
            spans.len(),
            located.rects.iter().filter(|r| !r.is_empty()).count(),
            start.elapsed().as_millis(),
            located.field
        );
        for (word, rects) in field.text.split_whitespace().zip(&located.rects).take(40) {
            println!("    {word}: {rects:?}");
        }
    }
    Ok(())
}
