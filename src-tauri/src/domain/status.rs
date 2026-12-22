//! Estado da conexão que a interface, a bandeja e as notificações mostram.

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Idle,
    WaitingLogin,
    Exchanging,
    Authorizing,
    Connecting,
    Connected,
    Reconnecting,
    Disconnecting,
    Error,
}

impl State {
    /// Livre para começar outra conexão.
    pub fn is_free(self) -> bool {
        matches!(self, State::Idle | State::Error)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    pub message: String,
    pub profile_id: Option<String>,
    /// IP recebido dentro da VPN.
    pub ip: Option<String>,
    /// Interface do túnel (ppp0).
    pub iface: Option<String>,
    /// Servidores DNS entregues pelo gateway.
    pub dns: Vec<String>,
    /// Impressão digital de um certificado que o usuário pode decidir confiar.
    pub untrusted_digest: Option<String>,
    /// Quando o túnel subiu (segundos desde 1970).
    pub since: Option<u64>,
    /// Quando o gateway deve encerrar a sessão, se o perfil diz a duração.
    pub expires_at: Option<u64>,
    /// A VPN vale só para os programas abertos no espaço isolado dela.
    pub isolated: bool,
}

impl Status {
    /// Estado inicial de um perfil.
    pub fn of(profile_id: &str, message: &str) -> Self {
        Status { profile_id: Some(profile_id.into()), ..Status::idle(message) }
    }

    pub fn idle(message: &str) -> Self {
        Status {
            state: State::Idle,
            message: message.into(),
            profile_id: None,
            ip: None,
            iface: None,
            dns: Vec::new(),
            untrusted_digest: None,
            since: None,
            expires_at: None,
            isolated: false,
        }
    }
}
