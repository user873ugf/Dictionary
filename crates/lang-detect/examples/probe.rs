//! Mostra o idioma de cada frase: `cargo run -p lang-detect --example probe -- "texto"`.
fn main() {
    let text = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let d = lang_detect::Detector::new(&lang_detect::Lang::DEFAULT);
    let units: Vec<u16> = text.encode_utf16().collect();
    for s in d.spans(&text, &lang_detect::Options::default()) {
        let t = String::from_utf16_lossy(&units[s.offset..s.offset + s.length]);
        println!("{:?} {:?} {:.2} | {t}", s.language, s.basis, s.confidence);
    }
}
