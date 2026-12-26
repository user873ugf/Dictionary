//! Janelas em camada (`wlr-layer-shell`), para o popup e o balão.
//!
//! No Wayland uma janela comum não escolhe onde abre nem fica fora do mosaico.
//! Uma camada, sim: ela é presa ao canto do monitor com uma margem, e a margem
//! é a posição. A `gtk-layer-shell` é a biblioteca que transforma a janela do
//! GTK em camada; daqui só saem as poucas funções dela que o app usa.

use std::ffi::{CString, c_char, c_int};

use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use tauri::WebviewWindow;

use crate::desktop::Area;

#[link(name = "gtk-layer-shell")]
unsafe extern "C" {
    fn gtk_layer_is_supported() -> c_int;
    fn gtk_layer_init_for_window(window: *mut gtk::ffi::GtkWindow);
    fn gtk_layer_set_namespace(window: *mut gtk::ffi::GtkWindow, namespace: *const c_char);
    fn gtk_layer_set_layer(window: *mut gtk::ffi::GtkWindow, layer: c_int);
    fn gtk_layer_set_monitor(
        window: *mut gtk::ffi::GtkWindow,
        monitor: *mut gtk::gdk::ffi::GdkMonitor,
    );
    fn gtk_layer_set_anchor(window: *mut gtk::ffi::GtkWindow, edge: c_int, anchor: c_int);
    fn gtk_layer_set_margin(window: *mut gtk::ffi::GtkWindow, edge: c_int, margin: c_int);
    fn gtk_layer_set_exclusive_zone(window: *mut gtk::ffi::GtkWindow, zone: c_int);
    fn gtk_layer_set_keyboard_mode(window: *mut gtk::ffi::GtkWindow, mode: c_int);
}

const LAYER_OVERLAY: c_int = 3;
const EDGE_LEFT: c_int = 0;
const EDGE_TOP: c_int = 2;

/// O que a camada faz com o teclado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Keyboard {
    /// Nunca recebe: o foco continua no programa em que o usuário escreve.
    Never = 0,
    /// Recebe assim que abre.
    Always = 1,
}

/// Transforma a janela em camada. Chame uma vez, na thread da interface, antes
/// de mostrá-la. Devolve `false` se o compositor não tem camadas.
pub fn prepare(window: &WebviewWindow, namespace: &str, keyboard: Keyboard) -> bool {
    let Ok(gtk_window) = window.gtk_window() else {
        return false;
    };
    let Ok(namespace) = CString::new(namespace) else {
        return false;
    };
    // O papel de uma superfície do Wayland não muda: a janela larga a que o
    // Tauri criou e ganha outra, já como camada.
    gtk_window.hide();
    gtk_window.unrealize();
    let ptr: *mut gtk::ffi::GtkWindow = gtk_window.upcast_ref::<gtk::Window>().to_glib_none().0;
    // SAFETY: a janela é válida enquanto `gtk_window` existe, e estamos na
    // thread do GTK (a única em que o Tauri entrega `gtk_window`).
    unsafe {
        if gtk_layer_is_supported() == 0 {
            return false;
        }
        gtk_layer_init_for_window(ptr);
        gtk_layer_set_namespace(ptr, namespace.as_ptr());
        gtk_layer_set_layer(ptr, LAYER_OVERLAY);
        // -1: a posição conta do canto do monitor, por cima das barras.
        gtk_layer_set_exclusive_zone(ptr, -1);
        gtk_layer_set_anchor(ptr, EDGE_LEFT, 1);
        gtk_layer_set_anchor(ptr, EDGE_TOP, 1);
        gtk_layer_set_keyboard_mode(ptr, keyboard as c_int);
    }
    true
}

/// Põe a camada em `area` (pixels lógicos da tela toda), dentro do monitor cujo
/// canto é `monitor`.
pub fn place(window: &WebviewWindow, monitor: (i32, i32), area: Area) {
    let Ok(gtk_window) = window.gtk_window() else {
        return;
    };
    let window = gtk_window.upcast_ref::<gtk::Window>();
    let ptr: *mut gtk::ffi::GtkWindow = window.to_glib_none().0;
    let gdk_monitor = gtk::gdk::Display::default().and_then(|display| {
        (0..display.n_monitors())
            .filter_map(|i| display.monitor(i))
            .find(|m| (m.geometry().x(), m.geometry().y()) == monitor)
    });
    let (width, height) = (area.width.round() as i32, area.height.round() as i32);
    window.set_size_request(width, height);
    window.resize(width, height);
    // SAFETY: como em `prepare`.
    unsafe {
        if let Some(m) = &gdk_monitor {
            gtk_layer_set_monitor(ptr, m.to_glib_none().0);
        }
        gtk_layer_set_margin(ptr, EDGE_LEFT, area.x.round() as i32 - monitor.0);
        gtk_layer_set_margin(ptr, EDGE_TOP, area.y.round() as i32 - monitor.1);
    }
}
