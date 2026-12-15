//! Reserva: copia a seleção com Ctrl+C simulado e depois devolve a área de
//! transferência exatamente como estava (texto, imagens, arquivos, HTML).

use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;

use super::keyboard;

/// Quanto esperar o usuário soltar as teclas do atalho.
const RELEASE_TIMEOUT: Duration = Duration::from_millis(800);
/// Quanto esperar o app copiar depois do Ctrl+C.
const COPY_TIMEOUT: Duration = Duration::from_millis(450);
/// Não guarda áreas de transferência gigantes (ex.: planilhas enormes).
const MAX_BACKUP_BYTES: usize = 64 * 1024 * 1024;

/// Formatos que não são memória global (handles GDI, formatos privados)
/// e por isso não podem ser copiados byte a byte.
fn is_restorable(format: u32) -> bool {
    !matches!(
        format,
        2       // CF_BITMAP (o CF_DIB equivalente é guardado)
        | 3     // CF_METAFILEPICT
        | 9     // CF_PALETTE
        | 14    // CF_ENHMETAFILE
        | 0x80  // CF_OWNERDISPLAY
        | 0x82 | 0x83 | 0x8E // CF_DSP*
        | 0x200..=0x3FF // CF_PRIVATEFIRST..CF_GDIOBJLAST
    )
}

/// Área de transferência aberta; fecha ao sair do escopo.
struct Opened;

impl Opened {
    fn open() -> Result<Self, String> {
        // Outro app pode estar com ela aberta por alguns milissegundos.
        for _ in 0..20 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Opened);
            }
            sleep(Duration::from_millis(10));
        }
        Err("a área de transferência está ocupada por outro programa".into())
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

/// Cópia dos formatos da área de transferência.
struct Backup(Vec<(u32, Vec<u8>)>);

impl Backup {
    fn take() -> Result<Self, String> {
        let _open = Opened::open()?;
        let mut items = Vec::new();
        let mut total = 0usize;
        let mut format = 0u32;
        loop {
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                break;
            }
            if !is_restorable(format) {
                continue;
            }
            let Some(bytes) = (unsafe { read_global(format) }) else {
                continue;
            };
            total += bytes.len();
            if total > MAX_BACKUP_BYTES {
                return Err(
                    "a área de transferência atual é grande demais para ser guardada".into(),
                );
            }
            items.push((format, bytes));
        }
        Ok(Backup(items))
    }

    fn restore(self) -> Result<(), String> {
        let _open = Opened::open()?;
        unsafe { EmptyClipboard() }.map_err(|e| e.to_string())?;
        for (format, bytes) in self.0 {
            unsafe {
                let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
                    continue;
                };
                let ptr = GlobalLock(mem) as *mut u8;
                if ptr.is_null() {
                    let _ = GlobalFree(Some(mem));
                    continue;
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
                let _ = GlobalUnlock(mem);
                // Em caso de sucesso, o sistema passa a ser dono da memória.
                if SetClipboardData(format, Some(HANDLE(mem.0))).is_err() {
                    let _ = GlobalFree(Some(mem));
                }
            }
        }
        Ok(())
    }
}

/// Lê um formato como bytes. A área de transferência precisa estar aberta.
unsafe fn read_global(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(format).ok()?;
        let mem = HGLOBAL(handle.0);
        let size = GlobalSize(mem);
        if size == 0 {
            return None;
        }
        let ptr = GlobalLock(mem) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
        let _ = GlobalUnlock(mem);
        Some(bytes)
    }
}

fn read_text() -> Result<Option<String>, String> {
    let _open = Opened::open()?;
    let Some(bytes) = (unsafe { read_global(CF_UNICODETEXT.0 as u32) }) else {
        return Ok(None);
    };
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    Ok(Some(String::from_utf16_lossy(&units)))
}

/// Copia a seleção do app em primeiro plano e restaura a área de transferência.
/// `Ok(None)` se o app não copiou nada (nada selecionado).
pub(super) fn copy_selection() -> Result<Option<String>, String> {
    let backup = Backup::take()?;
    let before = unsafe { GetClipboardSequenceNumber() };

    keyboard::release_modifiers(RELEASE_TIMEOUT);
    keyboard::send_ctrl_c();

    let deadline = Instant::now() + COPY_TIMEOUT;
    let mut copied = false;
    while Instant::now() < deadline {
        if unsafe { GetClipboardSequenceNumber() } != before {
            copied = true;
            break;
        }
        sleep(Duration::from_millis(10));
    }
    if !copied {
        return Ok(None);
    }
    // Alguns apps escrevem vários formatos em sequência; dá um respiro.
    sleep(Duration::from_millis(30));
    let text = read_text();
    let restored = backup.restore();
    let text = text?;
    restored?;
    Ok(text)
}
