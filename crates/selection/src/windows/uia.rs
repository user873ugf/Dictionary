//! Leitura da seleção via UI Automation (TextPattern).

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern,
    UIA_TextPatternId,
};
use windows::core::{Interface, Result};

/// Quantos níveis acima do elemento focado procurar um TextPattern.
/// Em navegadores o foco costuma estar num link ou parágrafo, e o
/// TextPattern fica no documento.
const MAX_ANCESTORS: usize = 10;

/// Tempo máximo de espera por apps que não respondem, em ms.
const TIMEOUT_MS: u32 = 800;

struct ComGuard(bool);

impl ComGuard {
    fn init() -> Self {
        // S_FALSE (já iniciado) também conta como sucesso e precisa do Uninitialize.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        ComGuard(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Texto selecionado no elemento focado (ou num ancestral dele).
/// `Ok(None)` quando o app não expõe a seleção por UI Automation.
pub(super) fn selected_text() -> Result<Option<String>> {
    let _com = ComGuard::init();
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        if let Ok(a2) = automation.cast::<IUIAutomation2>() {
            let _ = a2.SetConnectionTimeout(TIMEOUT_MS);
            let _ = a2.SetTransactionTimeout(TIMEOUT_MS);
        }
        let walker = automation.ControlViewWalker()?;
        let mut element = automation.GetFocusedElement()?;
        for _ in 0..=MAX_ANCESTORS {
            if let Some(text) = selection_of(&element) {
                return Ok(Some(text));
            }
            match walker.GetParentElement(&element) {
                Ok(parent) => element = parent,
                Err(_) => break,
            }
        }
        Ok(None)
    }
}

/// Seleção do elemento, se ele tiver TextPattern e uma seleção não vazia.
unsafe fn selection_of(element: &IUIAutomationElement) -> Option<String> {
    unsafe {
        let pattern: IUIAutomationTextPattern =
            element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let ranges = pattern.GetSelection().ok()?;
        let mut out = String::new();
        for i in 0..ranges.Length().ok()? {
            let range = ranges.GetElement(i).ok()?;
            let text = range.GetText(-1).ok()?.to_string();
            if !out.is_empty() && !text.is_empty() {
                out.push('\n');
            }
            out.push_str(&text);
        }
        crate::has_text(&out).then_some(out)
    }
}
