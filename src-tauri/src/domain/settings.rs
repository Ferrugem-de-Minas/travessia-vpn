//! Preferências do app (não de um perfil).

use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    /// Fechar a janela deixa o app na bandeja, com a VPN ligada.
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    /// Abre direto na bandeja, sem mostrar a janela.
    #[serde(default)]
    pub start_minimized: bool,
    /// Avisa quando conecta, cai ou reconecta.
    #[serde(default = "default_true")]
    pub notifications: bool,
    /// Perfil que conecta sozinho quando o app abre.
    #[serde(default)]
    pub auto_connect_id: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { close_to_tray: true, start_minimized: false, notifications: true, auto_connect_id: None }
    }
}
