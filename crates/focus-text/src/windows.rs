//! Leitura do campo em foco via UI Automation.
//!
//! A ordem das checagens importa: processo (próprio app, excluídos), campo
//! de senha e nomes sensíveis vêm antes de qualquer leitura do texto.

use std::hash::{Hash, Hasher};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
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
    GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, GetWindowThreadProcessId, HWND_TOPMOST,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::{Interface, PWSTR};

use crate::{
    AppInfo, Field, FieldKey, Focus, Located, Policy, Rect, Skip, is_excluded, is_sensitive_name,
    rects_from_doubles,
};

/// Tempo máximo de espera por apps que não respondem, em ms.
const TIMEOUT_MS: u32 = 800;

pub(crate) struct Reader {
    automation: IUIAutomation,
    com: bool,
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
        Ok(Reader { automation, com })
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
            read_element(&element, policy)
        }
    }

    pub(crate) fn locate(&self, key: FieldKey, spans: &[(usize, usize)]) -> Option<Located> {
        unsafe {
            let element = self.automation.GetFocusedElement().ok()?;
            if field_key(&element)? != key {
                return None;
            }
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
