//! Atalho do app no menu de programas, com o ícone.
//!
//! No Wayland a janela não leva o ícone: as barras de tarefas e os menus pegam
//! o nome que a janela informa (`app_id`), acham o atalho `<app_id>.desktop` e
//! usam o ícone dele. Sem o atalho, o app aparece sem ícone.

use std::io;
use std::path::{Path, PathBuf};

/// O `app_id` das janelas, que o GTK tira do nome do executável.
const APP_ID: &str = "dicionario";

const ICONS: &[(&str, &[u8])] = &[
    ("32x32", include_bytes!("../icons/32x32.png")),
    ("128x128", include_bytes!("../icons/128x128.png")),
    ("256x256", include_bytes!("../icons/128x128@2x.png")),
    ("512x512", include_bytes!("../icons/icon.png")),
];

/// Cria ou atualiza o atalho e o ícone do usuário. Um atalho instalado no
/// sistema (por um pacote) já traz os dois, e aí o app não faz nada.
pub fn install() {
    let Some(data) = user_data_dir() else {
        return;
    };
    if system_has_entry() {
        return;
    }
    let done = std::env::current_exe().and_then(|program| write(&data, &program, tauri::is_dev()));
    if let Err(e) = done {
        eprintln!("atalho no menu de programas: {e}");
    }
}

fn user_data_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
}

fn system_has_entry() -> bool {
    let list = std::env::var_os("XDG_DATA_DIRS")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    std::env::split_paths(&list).any(|dir| entry_path(&dir).exists())
}

fn entry_path(data: &Path) -> PathBuf {
    data.join("applications").join(format!("{APP_ID}.desktop"))
}

/// `dev`: o executável do `npm run tauri dev` não abre sozinho. O atalho dele
/// serve só para as barras acharem o ícone: fica fora do menu e não troca o de
/// um app já compilado.
fn write(data: &Path, program: &Path, dev: bool) -> io::Result<()> {
    for (size, png) in ICONS {
        let dir = data.join("icons/hicolor").join(size).join("apps");
        write_if_changed(&dir.join(format!("{APP_ID}.png")), png)?;
    }
    let entry = entry_path(data);
    if dev && entry.exists() {
        return Ok(());
    }
    write_if_changed(&entry, entry_text(program, dev).as_bytes())
}

fn write_if_changed(path: &Path, content: &[u8]) -> io::Result<()> {
    if std::fs::read(path).is_ok_and(|now| now == content) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, content)
}

fn entry_text(program: &Path, hidden: bool) -> String {
    let program = quoted(&program.display().to_string());
    let hidden = if hidden { "NoDisplay=true\n" } else { "" };
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Dicionário\n\
         Comment=Dicionário, tradutor e corretor\n\
         Exec={program}\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         Categories=Office;Dictionary;\n\
         StartupWMClass={APP_ID}\n\
         {hidden}"
    )
}

/// Caminho entre aspas para o `Exec`. As barras invertidas valem duas vezes:
/// uma no valor do arquivo e outra dentro das aspas.
fn quoted(program: &str) -> String {
    let mut out = String::from("\"");
    for c in program.chars() {
        match c {
            '\\' => out.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                out.push_str(r"\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_and_icons_are_installed() {
        let data = std::env::temp_dir().join(format!("dicionario-atalho-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let read = || std::fs::read_to_string(entry_path(&data)).unwrap();

        // Em modo de desenvolvimento, só para o ícone.
        write(&data, Path::new("/src/target/debug/dicionario"), true).unwrap();
        assert!(read().contains("NoDisplay=true\n"));

        write(&data, Path::new("/opt/meu app/dicionario"), false).unwrap();
        let text = read();
        assert!(text.contains("Exec=\"/opt/meu app/dicionario\"\n"));
        assert!(text.contains("Icon=dicionario\n"));
        assert!(!text.contains("NoDisplay"));
        for (size, png) in ICONS {
            let icon = data.join(format!("icons/hicolor/{size}/apps/dicionario.png"));
            assert_eq!(&std::fs::read(icon).unwrap(), png);
        }

        // O modo de desenvolvimento não troca o atalho de verdade.
        write(&data, Path::new("/src/target/debug/dicionario"), true).unwrap();
        assert_eq!(read(), text);
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn special_characters_in_the_path() {
        assert_eq!(quoted(r#"/a%b/$c/"d"\e"#), r#""/a%%b/\\$c/\\"d\\"\\\\e""#);
    }
}
