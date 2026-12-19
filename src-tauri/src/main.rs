// Evita abrir um console extra no Windows em release (inofensivo no Linux).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    travessia_lib::run()
}
