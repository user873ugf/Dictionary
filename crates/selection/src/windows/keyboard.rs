//! Teclado simulado: Ctrl+C e liberação dos modificadores do atalho.

use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};

/// Modificadores que podem estar presos pelo atalho global.
const MODIFIERS: [VIRTUAL_KEY; 8] = [
    VK_LCONTROL,
    VK_RCONTROL,
    VK_LMENU,
    VK_RMENU,
    VK_LSHIFT,
    VK_RSHIFT,
    VK_LWIN,
    VK_RWIN,
];

/// Tecla virtual sem uso (0xE8). Pressioná-la entre um Alt e a soltura dele
/// impede que o app abra o menu (mesmo truque do AutoHotkey).
const MASK_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

fn is_down(vk: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(vk.0 as i32) } as u16 & 0x8000) != 0
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// Espera o usuário soltar Ctrl/Alt/Shift/Win do atalho. Se continuarem
/// pressionados depois de `timeout`, solta-os por software, senão o Ctrl+C
/// simulado viraria Ctrl+Alt+C.
pub(super) fn release_modifiers(timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while MODIFIERS.iter().any(|&vk| is_down(vk)) && Instant::now() < deadline {
        sleep(Duration::from_millis(10));
    }
    let held: Vec<VIRTUAL_KEY> = MODIFIERS
        .iter()
        .copied()
        .filter(|&vk| is_down(vk))
        .collect();
    if held.is_empty() {
        return;
    }
    let mut inputs = vec![key(MASK_KEY, false), key(MASK_KEY, true)];
    inputs.extend(held.into_iter().map(|vk| key(vk, true)));
    // Versões genéricas também, para apps que olham VK_CONTROL/VK_MENU/VK_SHIFT.
    inputs.extend([VK_CONTROL, VK_MENU, VK_SHIFT].map(|vk| key(vk, true)));
    send(&inputs);
    sleep(Duration::from_millis(20));
}

/// Envia Ctrl+C para a janela em primeiro plano.
pub(super) fn send_ctrl_c() {
    send(&[
        key(VK_CONTROL, false),
        key(VK_C, false),
        key(VK_C, true),
        key(VK_CONTROL, true),
    ]);
}
