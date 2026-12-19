//! Mostra o texto que a aba Traduzir leria de um arquivo:
//! `cargo run -p doc-text --example extract -- arquivo.pdf`
fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("não consegui ler o arquivo");
        match doc_text::extract(&path, &bytes) {
            Ok((format, text)) => println!("== {path} ({format:?}) ==\n{text}\n"),
            Err(e) => println!("== {path}: {e}"),
        }
    }
}
