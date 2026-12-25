//! Leitura do campo em foco via UI Automation.
//!
//! A ordem das checagens importa: processo (próprio app, excluídos), campo
//! de senha e nomes sensíveis vêm antes de qualquer leitura do texto.

use std::hash::{Hash, Hasher};

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HALFTONE,
    ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt,
};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTextRange, IUIAutomationValuePattern, TextPatternRangeEndpoint_End,
    TextPatternRangeEndpoint_Start, TextUnit_Character, UIA_CONTROLTYPE_ID,
    UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
    UIA_IsReadOnlyAttributeId, UIA_TextPatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GUITHREADINFO, GWL_EXSTYLE, GetAncestor, GetClassNameW, GetForegroundWindow,
    GetGUIThreadInfo, GetWindowLongPtrW, GetWindowThreadProcessId, HWND_TOPMOST, IsIconic,
    IsWindowVisible, SMTO_ABORTIFHUNG, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SendMessageTimeoutW, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WDA_EXCLUDEFROMCAPTURE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WindowFromPoint,
};
use windows::core::{Interface, PWSTR};

use crate::{
    AppInfo, Field, FieldKey, Focus, Located, OcrWord, Policy, Rect, Skip, is_excluded,
    is_sensitive_name, match_ocr, rects_from_char_positions, rects_from_doubles,
};

/// Tempo máximo de espera por apps que não respondem, em ms.
const TIMEOUT_MS: u32 = 800;

pub(crate) struct Reader {
    automation: IUIAutomation,
    com: bool,
    /// Último campo lido, para as marcas ficarem quando o foco sai dele
    /// (só a referência ao campo, nunca o texto).
    kept: std::cell::RefCell<Option<Kept>>,
    /// Leitor de imagem do Windows (OCR), criado na primeira vez.
    engine: std::cell::RefCell<Option<OcrEngine>>,
    /// Última leitura da imagem do campo: hash do texto, retângulo, hora e
    /// as palavras (sem a imagem, que é descartada na hora).
    ocr: std::cell::RefCell<Option<OcrCache>>,
}

/// Hash do texto, retângulo do campo, hora da leitura e palavras lidas.
type OcrCache = (u64, Rect, std::time::Instant, Vec<OcrWord>);

/// Tempo em que a leitura da imagem do campo vale (rolagem, janela movida).
const OCR_TTL: std::time::Duration = std::time::Duration::from_millis(800);

struct Kept {
    key: FieldKey,
    element: IUIAutomationElement,
    /// Janela principal do app do campo (a que estava em primeiro plano).
    root: HWND,
}

impl Drop for Reader {
    fn drop(&mut self) {
        if self.com {
            unsafe { CoUninitialize() };
        }
    }
}

fn err(e: windows::core::Error) -> String {
    format!("UI Automation: {e}")
}

impl Reader {
    pub(crate) fn new() -> Result<Reader, String> {
        // S_FALSE (já iniciado) também conta como sucesso e precisa do Uninitialize.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let automation: IUIAutomation =
            match unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) } {
                Ok(a) => a,
                Err(e) => {
                    if com {
                        unsafe { CoUninitialize() };
                    }
                    return Err(err(e));
                }
            };
        if let Ok(a2) = automation.cast::<IUIAutomation2>() {
            unsafe {
                let _ = a2.SetConnectionTimeout(TIMEOUT_MS);
                let _ = a2.SetTransactionTimeout(TIMEOUT_MS);
            }
        }
        Ok(Reader {
            automation,
            com,
            kept: std::cell::RefCell::new(None),
            engine: std::cell::RefCell::new(None),
            ocr: std::cell::RefCell::new(None),
        })
    }

    pub(crate) fn read(&self, policy: &Policy) -> Result<Focus, String> {
        unsafe {
            // Janela em primeiro plano do próprio app: o conteúdo dela roda em
            // outro processo (msedgewebview2.exe), então o pid do elemento
            // não basta.
            let foreground = GetForegroundWindow();
            if !foreground.is_invalid() {
                let mut pid = 0u32;
                GetWindowThreadProcessId(foreground, Some(&mut pid));
                if pid == policy.own_pid {
                    return Ok(Focus::Skipped {
                        app: None,
                        reason: Skip::OwnApp,
                    });
                }
            }
            let element = match self.automation.GetFocusedElement() {
                Ok(e) => e,
                // Sem foco (área de trabalho) ou app que não responde.
                Err(_) => return Ok(Focus::Nothing),
            };
            let focus = read_element(&element, policy);
            if let Ok(Focus::Field(field)) = &focus {
                let same = self
                    .kept
                    .borrow()
                    .as_ref()
                    .is_some_and(|k| k.key == field.key);
                if !same || !foreground.is_invalid() {
                    *self.kept.borrow_mut() = Some(Kept {
                        key: field.key,
                        element: element.clone(),
                        root: foreground,
                    });
                }
            }
            focus
        }
    }

    /// Estado do último campo lido quando o foco já saiu dele: o hash do
    /// texto e o retângulo. `None` se ele sumiu, a janela foi minimizada ou
    /// outra janela o cobre.
    pub(crate) fn kept(&self, key: FieldKey) -> Option<(u64, Rect)> {
        unsafe {
            let kept = self.kept.borrow();
            let k = kept.as_ref().filter(|k| k.key == key)?;
            if field_key(&k.element)? != key {
                return None;
            }
            if !k.root.is_invalid()
                && (!IsWindowVisible(k.root).as_bool() || IsIconic(k.root).as_bool())
            {
                return None;
            }
            let r = k.element.CurrentBoundingRectangle().ok()?;
            let bounds = Rect {
                left: r.left,
                top: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            };
            if bounds.width <= 0 || bounds.height <= 0 {
                return None;
            }
            // Outra janela por cima do meio do campo: as marcas saem.
            if !self.shows(
                k.root,
                bounds.left + bounds.width / 2,
                bounds.top + bounds.height / 2,
            ) {
                return None;
            }
            let text = element_text(&k.element)?;
            Some((crate::text_hash(&text), bounds))
        }
    }

    /// O ponto mostra a janela `root` (ou uma janela do próprio Dicionário,
    /// como o selo e o balão, que ficam por cima de propósito)?
    unsafe fn shows(&self, root: HWND, x: i32, y: i32) -> bool {
        unsafe {
            if root.is_invalid() {
                return true;
            }
            let hit = WindowFromPoint(POINT { x, y });
            if hit.is_invalid() {
                return false;
            }
            let top = GetAncestor(hit, GA_ROOT);
            if top == root {
                return true;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(top, Some(&mut pid));
            pid == std::process::id()
        }
    }

    pub(crate) fn locate(
        &self,
        key: FieldKey,
        spans: &[(usize, usize)],
        text: &str,
        ocr: bool,
    ) -> Option<Located> {
        unsafe {
            // O campo em foco, ou o último lido (o usuário clicou fora dele).
            let focused = self
                .automation
                .GetFocusedElement()
                .ok()
                .filter(|e| field_key(e) == Some(key));
            let (element, root) = match focused {
                Some(e) => (e, self.kept_root(key)),
                None => {
                    let kept = self.kept.borrow();
                    let k = kept.as_ref().filter(|k| k.key == key)?;
                    (k.element.clone(), Some(k.root))
                }
            };
            let mut located = self.locate_in(&element, spans, text, ocr)?;
            // Trechos cobertos por outra janela (um menu, outro app) saem.
            if let Some(root) = root {
                for rects in &mut located.rects {
                    rects.retain(|r| self.shows(root, r.left + r.width / 2, r.top + r.height / 2));
                }
            }
            Some(located)
        }
    }

    pub(crate) fn field_window(&self, key: FieldKey) -> Option<isize> {
        self.kept_root(key)
            .filter(|h| !h.is_invalid())
            .map(|h| h.0 as isize)
    }

    fn kept_root(&self, key: FieldKey) -> Option<HWND> {
        self.kept
            .borrow()
            .as_ref()
            .filter(|k| k.key == key)
            .map(|k| k.root)
    }

    unsafe fn locate_in(
        &self,
        element: &IUIAutomationElement,
        spans: &[(usize, usize)],
        text: &str,
        ocr: bool,
    ) -> Option<Located> {
        unsafe {
            let by_pattern = text_pattern_locate(element, spans);
            if by_pattern
                .as_ref()
                .is_some_and(|l| l.rects.iter().any(|r| !r.is_empty()))
            {
                return by_pattern;
            }
            // Campos Edit clássicos do Windows (Bloco de Notas antigo, muitos
            // formulários) às vezes não dão as posições pela UI Automation:
            // pergunta direto ao campo, que responde com mensagens simples.
            if let Ok(hwnd) = element.CurrentNativeWindowHandle()
                && let Some(located) = edit_locate(hwnd, spans)
                && located.rects.iter().any(|r| !r.is_empty())
            {
                return Some(located);
            }
            // Último recurso: ler a imagem do próprio campo (OCR) e achar as
            // palavras do texto nela.
            if ocr && !text.trim().is_empty() {
                let r = element.CurrentBoundingRectangle().ok()?;
                let bounds = Rect {
                    left: r.left,
                    top: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                };
                let words = self.ocr_words(crate::text_hash(text), bounds)?;
                return Some(Located {
                    rects: match_ocr(text, spans, &words),
                    caret: by_pattern.and_then(|l| l.caret),
                });
            }
            by_pattern
        }
    }

    /// Palavras lidas na imagem do campo, reaproveitando a última leitura
    /// enquanto o texto e o lugar não mudam (por pouco tempo, por causa da
    /// rolagem).
    fn ocr_words(&self, hash: u64, bounds: Rect) -> Option<Vec<OcrWord>> {
        if bounds.width <= 0 || bounds.height <= 0 {
            return None;
        }
        if let Some((h, b, at, words)) = self.ocr.borrow().as_ref()
            && *h == hash
            && *b == bounds
            && at.elapsed() < OCR_TTL
        {
            return Some(words.clone());
        }
        if self.engine.borrow().is_none() {
            let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;
            *self.engine.borrow_mut() = Some(engine);
        }
        let words = {
            let engine = self.engine.borrow();
            recognize(engine.as_ref()?, bounds)?
        };
        *self.ocr.borrow_mut() = Some((hash, bounds, std::time::Instant::now(), words.clone()));
        Some(words)
    }
}

/// Copia a área `bounds` da tela (pixels físicos) em BGRA, ampliada
/// `scale` vezes (o OCR lê melhor letras maiores). A imagem fica só na
/// memória e é descartada pelo chamador.
unsafe fn capture(bounds: Rect, scale: i32) -> Option<(Vec<u8>, i32, i32)> {
    unsafe {
        let (w, h) = (bounds.width * scale, bounds.height * scale);
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bitmap.into());
        SetStretchBltMode(mem, HALFTONE);
        let copied = StretchBlt(
            mem,
            0,
            0,
            w,
            h,
            Some(screen),
            bounds.left,
            bounds.top,
            bounds.width,
            bounds.height,
            SRCCOPY,
        )
        .as_bool();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Negativa: linhas de cima para baixo.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(
            mem,
            bitmap,
            0,
            h as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(mem, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if !copied || lines == 0 {
            return None;
        }
        for px in pixels.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Some((pixels, w, h))
    }
}

/// Lê as palavras da área `bounds` da tela com o OCR do Windows (offline).
fn recognize(engine: &OcrEngine, bounds: Rect) -> Option<Vec<OcrWord>> {
    let max = OcrEngine::MaxImageDimension().unwrap_or(2600) as i32;
    let largest = bounds.width.max(bounds.height);
    if largest > max {
        return None;
    }
    let scale = if largest * 2 <= max { 2 } else { 1 };
    let (pixels, w, h) = unsafe { capture(bounds, scale)? };
    let buffer = CryptographicBuffer::CreateFromByteArray(&pixels).ok()?;
    drop(pixels);
    let bitmap =
        SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w, h).ok()?;
    let result = engine.RecognizeAsync(&bitmap).ok()?.join().ok()?;
    let mut words = Vec::new();
    for line in result.Lines().ok()? {
        for word in line.Words().ok()? {
            let r = word.BoundingRect().ok()?;
            words.push(OcrWord {
                text: word.Text().ok()?.to_string(),
                rect: Rect {
                    left: bounds.left + (r.X / scale as f32).round() as i32,
                    top: bounds.top + (r.Y / scale as f32).round() as i32,
                    width: (r.Width / scale as f32).round() as i32,
                    height: (r.Height / scale as f32).round() as i32,
                },
            });
        }
    }
    Some(words)
}

/// Texto do campo (TextPattern ou ValuePattern), só para comparar.
unsafe fn element_text(element: &IUIAutomationElement) -> Option<String> {
    unsafe {
        if let Ok(tp) = element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            && let Ok(range) = tp.DocumentRange()
        {
            let max = i32::try_from(crate::MAX_CHARS + 1).unwrap_or(i32::MAX);
            return range.GetText(max).ok().map(|s| s.to_string());
        }
        let vp: IUIAutomationValuePattern = element.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
        vp.CurrentValue().ok().map(|s| s.to_string())
    }
}

/// Posições pelo TextPattern da UI Automation.
unsafe fn text_pattern_locate(
    element: &IUIAutomationElement,
    spans: &[(usize, usize)],
) -> Option<Located> {
    unsafe {
        let pattern: IUIAutomationTextPattern =
            element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let doc = pattern.DocumentRange().ok()?;
        let rects = spans
            .iter()
            .map(|&(start, len)| span_rects(&doc, start, len).unwrap_or_default())
            .collect();
        Some(Located {
            rects,
            caret: caret_offset(&pattern, &doc),
        })
    }
}

const EM_GETSEL: u32 = 0x00B0;
const EM_LINEINDEX: u32 = 0x00BB;
const EM_POSFROMCHAR: u32 = 0x00D6;
/// Maior trecho medido caractere por caractere.
const MAX_SPAN_CHARS: usize = 200;

/// Envia uma mensagem ao campo sem travar se o app não responder.
unsafe fn send(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> Option<usize> {
    unsafe {
        let mut out = 0usize;
        let ok = SendMessageTimeoutW(
            hwnd,
            msg,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            TIMEOUT_MS,
            Some(&mut out),
        );
        (ok.0 != 0).then_some(out)
    }
}

/// Canto de cima, à esquerda, do caractere `index` (coordenadas do campo).
unsafe fn char_pos(hwnd: HWND, index: usize) -> Option<(i32, i32)> {
    unsafe {
        let r = send(hwnd, EM_POSFROMCHAR, index, 0)? as u32;
        (r != u32::MAX).then_some((
            (r & 0xFFFF) as u16 as i16 as i32,
            (r >> 16) as u16 as i16 as i32,
        ))
    }
}

/// Posições num campo Edit clássico (classe "Edit"), por `EM_POSFROMCHAR`.
/// Só nessa classe: no RichEdit a mesma mensagem usa um ponteiro, que não
/// atravessa processos.
unsafe fn edit_locate(hwnd: HWND, spans: &[(usize, usize)]) -> Option<Located> {
    unsafe {
        if hwnd.is_invalid() {
            return None;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class);
        let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
        if !class.eq_ignore_ascii_case("Edit") {
            return None;
        }
        let height = line_height(hwnd)?;
        let mut origin = POINT { x: 0, y: 0 };
        if !ClientToScreen(hwnd, &mut origin).as_bool() {
            return None;
        }
        let rects = spans
            .iter()
            .map(|&(start, len)| {
                let len = len.min(MAX_SPAN_CHARS);
                let chars: Vec<_> = (start..start + len).map(|i| char_pos(hwnd, i)).collect();
                let after = char_pos(hwnd, start + len);
                rects_from_char_positions(&chars, after, height)
                    .into_iter()
                    .map(|r| Rect {
                        left: r.left + origin.x,
                        top: r.top + origin.y,
                        ..r
                    })
                    .collect()
            })
            .collect();
        // Cursor: começo e fim da seleção iguais.
        let caret = send(hwnd, EM_GETSEL, 0, 0).and_then(|r| {
            let (from, to) = (r & 0xFFFF, (r >> 16) & 0xFFFF);
            (from == to).then_some(from)
        });
        Some(Located { rects, caret })
    }
}

/// Altura da linha: a do cursor de texto do app, ou a distância entre as
/// duas primeiras linhas.
unsafe fn line_height(hwnd: HWND) -> Option<i32> {
    unsafe {
        let thread = GetWindowThreadProcessId(hwnd, None);
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(thread, &mut info).is_ok() && info.hwndCaret == hwnd {
            let h = info.rcCaret.bottom - info.rcCaret.top;
            if h > 0 {
                return Some(h);
            }
        }
        let second = send(hwnd, EM_LINEINDEX, 1, 0)? as isize as i32;
        if second > 0
            && let (Some((_, y0)), Some((_, y1))) =
                (char_pos(hwnd, 0), char_pos(hwnd, second as usize))
            && y1 > y0
        {
            return Some(y1 - y0);
        }
        Some(16)
    }
}

/// Identidade do campo (igual à de [`read_element`]).
unsafe fn field_key(element: &IUIAutomationElement) -> Option<FieldKey> {
    unsafe {
        let pid = element.CurrentProcessId().ok()? as u32;
        let control = element.CurrentControlType().ok()?;
        let id = element
            .CurrentAutomationId()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let class = element
            .CurrentClassName()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let window = element
            .CurrentNativeWindowHandle()
            .map(|h| h.0 as isize)
            .unwrap_or(0);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        id.hash(&mut h);
        class.hash(&mut h);
        Some(FieldKey {
            pid,
            window,
            control: control.0,
            runtime: h.finish(),
        })
    }
}

/// Retângulos do trecho `start..start+len` (em caracteres do documento).
unsafe fn span_rects(doc: &IUIAutomationTextRange, start: usize, len: usize) -> Option<Vec<Rect>> {
    unsafe {
        let range = doc.Clone().ok()?;
        // Fecha o trecho no começo do documento e anda até o erro.
        range
            .MoveEndpointByRange(
                TextPatternRangeEndpoint_End,
                &range,
                TextPatternRangeEndpoint_Start,
            )
            .ok()?;
        let start = i32::try_from(start).ok()?;
        if start > 0 && range.Move(TextUnit_Character, start).ok()? != start {
            return None;
        }
        let len = i32::try_from(len).ok()?;
        range
            .MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, len)
            .ok()?;
        let array = range.GetBoundingRectangles().ok()?;
        Some(rects_from_doubles(&doubles(array)))
    }
}

/// Posição do cursor de texto em unidades UTF-16 (só com o cursor piscando,
/// sem uma seleção).
unsafe fn caret_offset(
    pattern: &IUIAutomationTextPattern,
    doc: &IUIAutomationTextRange,
) -> Option<usize> {
    unsafe {
        let selection = pattern.GetSelection().ok()?;
        if selection.Length().ok()? != 1 {
            return None;
        }
        let caret = selection.GetElement(0).ok()?;
        let empty = caret
            .CompareEndpoints(
                TextPatternRangeEndpoint_Start,
                &caret,
                TextPatternRangeEndpoint_End,
            )
            .ok()?;
        if empty != 0 {
            return None;
        }
        let before = doc.Clone().ok()?;
        before
            .MoveEndpointByRange(
                TextPatternRangeEndpoint_End,
                &caret,
                TextPatternRangeEndpoint_Start,
            )
            .ok()?;
        let text = before.GetText(-1).ok()?.to_string();
        Some(text.encode_utf16().count())
    }
}

/// Lê e libera um SAFEARRAY de `double`.
unsafe fn doubles(array: *mut SAFEARRAY) -> Vec<f64> {
    unsafe {
        if array.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if let (Ok(lo), Ok(hi)) = (SafeArrayGetLBound(array, 1), SafeArrayGetUBound(array, 1)) {
            let n = (hi - lo + 1).max(0) as usize;
            let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
            if n > 0 && SafeArrayAccessData(array, &mut data).is_ok() {
                out.extend_from_slice(std::slice::from_raw_parts(data as *const f64, n));
                let _ = SafeArrayUnaccessData(array);
            }
        }
        let _ = SafeArrayDestroy(array);
        out
    }
}

unsafe fn read_element(element: &IUIAutomationElement, policy: &Policy) -> Result<Focus, String> {
    unsafe {
        let pid = element.CurrentProcessId().map_err(err)? as u32;
        let app = AppInfo {
            process: process_name(pid).unwrap_or_default(),
            pid,
        };
        let skip = |reason| {
            Ok(Focus::Skipped {
                app: Some(app.clone()),
                reason,
            })
        };
        if pid == policy.own_pid {
            return skip(Skip::OwnApp);
        }
        if is_excluded(&app.process, &policy.excluded_apps) {
            return skip(Skip::ExcludedApp);
        }
        if element
            .CurrentIsPassword()
            .map(|b| b.as_bool())
            .unwrap_or(true)
        {
            // Na dúvida (o app não respondeu), trata como senha.
            return skip(Skip::Password);
        }
        let name = element
            .CurrentName()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let id = element
            .CurrentAutomationId()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let help = element
            .CurrentHelpText()
            .map(|s| s.to_string())
            .unwrap_or_default();
        if is_sensitive_name(&[&name, &id, &help]) {
            return skip(Skip::Sensitive);
        }
        let control = element
            .CurrentControlType()
            .unwrap_or(UIA_CONTROLTYPE_ID(0));
        if control == UIA_ComboBoxControlTypeId {
            return skip(Skip::NotEditable);
        }
        let is_edit = control == UIA_EditControlTypeId;
        let text_pattern: Option<IUIAutomationTextPattern> =
            element.GetCurrentPatternAs(UIA_TextPatternId).ok();
        let value_pattern: Option<IUIAutomationValuePattern> =
            element.GetCurrentPatternAs(UIA_ValuePatternId).ok();
        if !is_edit && text_pattern.is_none() {
            return skip(Skip::NotEditable);
        }
        if let Some(v) = &value_pattern
            && v.CurrentIsReadOnly().map(|b| b.as_bool()).unwrap_or(false)
        {
            return skip(Skip::ReadOnly);
        }
        let limit = if policy.max_chars == 0 {
            crate::MAX_CHARS
        } else {
            policy.max_chars
        };
        let text = if let Some(tp) = &text_pattern {
            let range = tp.DocumentRange().map_err(err)?;
            // Só lê se o texto for editável. Num campo (Edit), "não sei" vale
            // como editável; num documento ou em outros controles, só um
            // "não é somente leitura" explícito (a página de um site é um
            // documento somente leitura).
            let read_only = range
                .GetAttributeValue(UIA_IsReadOnlyAttributeId)
                .ok()
                .and_then(|v: VARIANT| bool::try_from(&v).ok());
            match read_only {
                Some(true) => return skip(Skip::ReadOnly),
                None if !is_edit => return skip(Skip::ReadOnly),
                _ => {}
            }
            let max = i32::try_from(limit + 1).unwrap_or(i32::MAX);
            range.GetText(max).map(|s| s.to_string()).ok()
        } else {
            value_pattern
                .as_ref()
                .and_then(|v| v.CurrentValue().ok())
                .map(|s| s.to_string())
        };
        let Some(text) = text else {
            return skip(Skip::NoText);
        };
        if text.chars().count() > limit {
            return skip(Skip::TooLong);
        }
        let control_name = if is_edit {
            "Edit"
        } else if control == UIA_DocumentControlTypeId {
            "Document"
        } else {
            "Outro"
        };
        let bounds = element
            .CurrentBoundingRectangle()
            .map(|r| Rect {
                left: r.left,
                top: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            })
            .unwrap_or_default();
        let key = field_key(element).unwrap_or_default();
        Ok(Focus::Field(Field {
            app,
            key,
            control: control_name,
            bounds,
            text,
        }))
    }
}

/// Nome do executável de um processo ("WhatsApp.exe").
fn process_name(pid: u32) -> Option<String> {
    unsafe {
        let handle: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().map(str::to_string)
    }
}

/// Esconde a janela direto pelo Windows. O `hide()` do Tauri não esconde
/// uma janela que ele não mostrou (a que [`show_without_focus`] abriu): ele
/// acha que ela já está escondida e não faz nada.
pub(crate) fn hide_window(hwnd: isize) {
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut core::ffi::c_void), SW_HIDE);
    }
}

/// Mostra a janela sem ativá-la (o foco fica no app em que o usuário digita)
/// e a deixa sempre no topo e fora da barra de tarefas e do Alt+Tab.
pub(crate) fn show_without_focus(hwnd: isize) {
    unsafe {
        let hwnd = HWND(hwnd as *mut core::ffi::c_void);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let wanted = ex | WS_EX_NOACTIVATE.0 as isize | WS_EX_TOOLWINDOW.0 as isize;
        if wanted != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted);
        }
        // As janelas do app (sublinhado, selo, balão) ficam fora das
        // capturas de tela, para não atrapalhar a leitura da imagem do campo.
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}
