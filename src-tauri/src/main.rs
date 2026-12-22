// Evita abrir um console extra no Windows em release (inofensivo no Linux).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `travessia-vpn mcp`: o servidor MCP do terminal, no lugar da janela.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("mcp") => return travessia_lib::mcp::stdio(),
        Some("diagnose") => return travessia_lib::diagnose(&args[1..]),
        _ => {}
    }
    travessia_lib::run()
}
