// Evita abrir um console extra no Windows em builds de release. NÃO REMOVER.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    dicionario_lib::run()
}
