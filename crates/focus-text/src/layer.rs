//! Camada das marcas no Windows: uma janela em camadas (`WS_EX_LAYERED`)
//! desenhada direto com `UpdateLayeredWindow`, sem WebView. Ela não recebe
//! cliques nem foco, fica fora das capturas de tela e anda junto com a
//! janela do app pelo aviso de movimento do Windows
//! (`EVENT_OBJECT_LOCATIONCHANGE`), sem esperar a próxima leitura.
//!
//! Tudo roda numa thread própria, com a fila de mensagens que a janela e os
//! avisos precisam; as outras threads mandam comandos por um canal.

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART,
    EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART, GetMessageW, GetWindowRect,
    GetWindowThreadProcessId, HWND_TOPMOST, MSG, OBJID_WINDOW, PostThreadMessageW,
    RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, ULW_ALPHA,
    UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    WM_APP, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

use crate::Rect;
use crate::paint::{PaintMark, paint};

enum Cmd {
    Show(Rect, Vec<PaintMark>),
    Hide,
    Follow(isize, Vec<isize>),
    Quit,
}

pub(crate) struct Layer {
    tx: Sender<Cmd>,
    thread: u32,
}

impl Layer {
    pub(crate) fn new() -> Option<Layer> {
        let (tx, rx) = channel();
        let (ready_tx, ready_rx) = channel();
        std::thread::Builder::new()
            .name("corretor-camada".into())
            .spawn(move || run(rx, ready_tx))
            .ok()?;
        let thread = ready_rx.recv().ok()??;
        Some(Layer { tx, thread })
    }

    fn send(&self, cmd: Cmd) {
        if self.tx.send(cmd).is_ok() {
            unsafe {
                let _ = PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub(crate) fn show(&self, area: Rect, marks: Vec<PaintMark>) {
        self.send(Cmd::Show(area, marks));
    }

    pub(crate) fn hide(&self) {
        self.send(Cmd::Hide);
    }

    pub(crate) fn follow(&self, window: isize, companions: Vec<isize>) {
        self.send(Cmd::Follow(window, companions));
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        self.send(Cmd::Quit);
    }
}

/// Estado da thread da camada (os avisos do Windows chegam numa função sem
/// contexto, então fica numa variável da thread).
struct State {
    hwnd: HWND,
    visible: bool,
    pos: (i32, i32),
    /// Janela do app seguida e o último retângulo dela.
    target: HWND,
    target_rect: RECT,
    /// Outras janelas que andam junto (o selo de erros).
    companions: Vec<HWND>,
    /// O usuário está arrastando a janela: as posições lidas do app estão
    /// atrasadas, então só o aviso de movimento move a camada.
    moving: bool,
    hooks: Vec<HWINEVENTHOOK>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn run(rx: Receiver<Cmd>, ready: Sender<Option<u32>>) {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            let _ = ready.send(None);
            return;
        };
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: module.into(),
            lpszClassName: w!("DicionarioMarcasDoCorretor"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        let hwnd = match CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            w!("DicionarioMarcasDoCorretor"),
            w!("Dicionário: marcas do corretor"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(module.into()),
            None,
        ) {
            Ok(h) => h,
            Err(_) => {
                let _ = ready.send(None);
                return;
            }
        };
        // Fora das capturas de tela (e da leitura da imagem do campo).
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                hwnd,
                visible: false,
                pos: (0, 0),
                target: HWND::default(),
                target_rect: RECT::default(),
                companions: Vec::new(),
                moving: false,
                hooks: Vec::new(),
            })
        });
        let _ = ready.send(Some(GetCurrentThreadId()));
        let mut msg = MSG::default();
        'outer: loop {
            if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                break;
            }
            while let Ok(cmd) = rx.try_recv() {
                if matches!(cmd, Cmd::Quit) {
                    break 'outer;
                }
                STATE.with(|s| {
                    if let Some(state) = s.borrow_mut().as_mut() {
                        handle(state, cmd);
                    }
                });
            }
            if msg.message != WM_APP {
                DispatchMessageW(&msg);
            }
        }
        STATE.with(|s| {
            if let Some(state) = s.borrow_mut().take() {
                unhook(&state.hooks);
                let _ = DestroyWindow(state.hwnd);
            }
        });
    }
}

unsafe fn handle(state: &mut State, cmd: Cmd) {
    unsafe {
        match cmd {
            Cmd::Show(area, marks) => {
                if state.moving {
                    return;
                }
                if marks.is_empty() || area.width <= 0 || area.height <= 0 {
                    hide(state);
                    return;
                }
                if draw(state.hwnd, area, &marks) {
                    state.pos = (area.left, area.top);
                    if !state.visible {
                        let _ = ShowWindow(state.hwnd, SW_SHOWNOACTIVATE);
                        state.visible = true;
                    }
                    let _ = SetWindowPos(
                        state.hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
            Cmd::Hide => hide(state),
            Cmd::Follow(window, companions) => {
                let window = HWND(window as *mut core::ffi::c_void);
                state.companions = companions
                    .into_iter()
                    .map(|h| HWND(h as *mut core::ffi::c_void))
                    .collect();
                if window == state.target {
                    return;
                }
                unhook(&state.hooks);
                state.hooks.clear();
                state.moving = false;
                state.target = window;
                if window.is_invalid() {
                    return;
                }
                let _ = GetWindowRect(window, &mut state.target_rect);
                let mut pid = 0u32;
                let thread = GetWindowThreadProcessId(window, Some(&mut pid));
                let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
                for (min, max) in [
                    (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
                    (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
                    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                ] {
                    let hook = SetWinEventHook(min, max, None, Some(on_event), pid, thread, flags);
                    if !hook.is_invalid() {
                        state.hooks.push(hook);
                    }
                }
            }
            Cmd::Quit => {}
        }
    }
}

unsafe fn hide(state: &mut State) {
    unsafe {
        if state.visible {
            let _ = ShowWindow(state.hwnd, SW_HIDE);
            state.visible = false;
        }
    }
}

unsafe fn unhook(hooks: &[HWINEVENTHOOK]) {
    unsafe {
        for h in hooks {
            let _ = UnhookWinEvent(*h);
        }
    }
}

/// Aviso do Windows sobre a janela seguida: move a camada (e o selo) junto,
/// na hora; esconde ao redimensionar (o texto muda de lugar) ou minimizar.
unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    unsafe {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let Some(state) = s.as_mut() else {
                return;
            };
            if hwnd != state.target || hwnd.is_invalid() {
                return;
            }
            match event {
                EVENT_SYSTEM_MOVESIZESTART => state.moving = true,
                EVENT_SYSTEM_MOVESIZEEND => state.moving = false,
                EVENT_SYSTEM_MINIMIZESTART => hide(state),
                EVENT_OBJECT_LOCATIONCHANGE
                    if id_object == OBJID_WINDOW.0 && id_child == CHILDID_SELF as i32 =>
                {
                    let mut now = RECT::default();
                    if GetWindowRect(hwnd, &mut now).is_err() {
                        return;
                    }
                    let old = state.target_rect;
                    state.target_rect = now;
                    let resized = (now.right - now.left) != (old.right - old.left)
                        || (now.bottom - now.top) != (old.bottom - old.top);
                    if resized {
                        hide(state);
                        return;
                    }
                    let (dx, dy) = (now.left - old.left, now.top - old.top);
                    if dx == 0 && dy == 0 {
                        return;
                    }
                    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
                    if state.visible {
                        state.pos = (state.pos.0 + dx, state.pos.1 + dy);
                        let _ =
                            SetWindowPos(state.hwnd, None, state.pos.0, state.pos.1, 0, 0, flags);
                    }
                    for c in &state.companions {
                        let mut r = RECT::default();
                        if GetWindowRect(*c, &mut r).is_ok() {
                            let _ = SetWindowPos(*c, None, r.left + dx, r.top + dy, 0, 0, flags);
                        }
                    }
                }
                _ => {}
            }
        });
    }
}

/// Desenha as marcas e põe a janela sobre `area` (pixels físicos).
unsafe fn draw(hwnd: HWND, area: Rect, marks: &[PaintMark]) -> bool {
    unsafe {
        let (w, h) = (area.width, area.height);
        let canvas = paint(w as u32, h as u32, marks);
        let screen = GetDC(None);
        if screen.is_invalid() {
            return false;
        }
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let ok = match CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bitmap) if !bits.is_null() => {
                std::ptr::copy_nonoverlapping(
                    canvas.pixels.as_ptr(),
                    bits as *mut u8,
                    canvas.pixels.len(),
                );
                let old = SelectObject(mem, bitmap.into());
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let done = UpdateLayeredWindow(
                    hwnd,
                    Some(screen),
                    Some(&POINT {
                        x: area.left,
                        y: area.top,
                    }),
                    Some(&SIZE { cx: w, cy: h }),
                    Some(mem),
                    Some(&POINT { x: 0, y: 0 }),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )
                .is_ok();
                SelectObject(mem, old);
                let _ = DeleteObject(bitmap.into());
                done
            }
            _ => false,
        };
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        ok
    }
}
