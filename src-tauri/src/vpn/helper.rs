//! Conversa com o `travessia-helper`, a única parte que roda como root (via pkexec).
//!
//! Protocolo 2:
//! - argumentos: `connect --host H --port P [--realm R] [--username U] [--trusted-cert D]...
//!   [--no-dns] [--no-routes] [--half-internet-routes] [--persistent S]`;
//! - entrada padrão: uma linha `<nome> <base64>` por segredo (cookie, password, otp, cert, key,
//!   pempass) e depois `end`. Segredos nunca vão na linha de comando, para não aparecer no `ps`;
//! - em seguida a entrada vira canal de controle: `stop` ou o fim da entrada derrubam o túnel.

use crate::domain::profile::{Profile, RECONNECT_INTERVAL};
use base64::{engine::general_purpose::STANDARD, Engine};

pub const PROTOCOL: u32 = 2;
pub const DEFAULT_PATH: &str = "/usr/lib/travessia-vpn/travessia-helper";

/// Caminho do helper. Em desenvolvimento dá para apontar outro com TRAVESSIA_HELPER.
pub fn path() -> String {
    std::env::var("TRAVESSIA_HELPER").unwrap_or_else(|_| DEFAULT_PATH.to_string())
}

/// Pergunta ao helper instalado qual protocolo ele fala. Roda como o usuário, sem pkexec.
pub fn installed_protocol(path: &str) -> Option<u32> {
    let out = std::process::Command::new(path).arg("version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// O que vai pela entrada padrão do helper.
#[derive(Default)]
pub struct Secrets {
    pub cookie: Option<String>,
    pub password: Option<String>,
    pub otp: Option<String>,
    pub cert_pem: Option<Vec<u8>>,
    pub key_pem: Option<Vec<u8>>,
    pub pem_passphrase: Option<String>,
}

impl Secrets {
    pub fn stdin_block(&self) -> String {
        let mut out = String::new();
        let mut put = |name: &str, bytes: Option<&[u8]>| {
            if let Some(b) = bytes.filter(|b| !b.is_empty()) {
                out.push_str(name);
                out.push(' ');
                out.push_str(&STANDARD.encode(b));
                out.push('\n');
            }
        };
        put("cookie", self.cookie.as_deref().map(str::as_bytes));
        put("password", self.password.as_deref().map(str::as_bytes));
        put("otp", self.otp.as_deref().map(str::as_bytes));
        put("cert", self.cert_pem.as_deref());
        put("key", self.key_pem.as_deref());
        put("pempass", self.pem_passphrase.as_deref().map(str::as_bytes));
        out.push_str("end\n");
        out
    }
}

/// Argumentos depois de `pkexec <helper>`.
pub fn args(p: &Profile) -> Vec<String> {
    let mut a: Vec<String> = vec!["connect".into(), "--host".into(), p.host.clone(), "--port".into(), p.port.to_string()];
    if !p.realm.is_empty() {
        a.extend(["--realm".into(), p.realm.clone()]);
    }
    if !p.username.is_empty() && p.auth != crate::domain::profile::AuthKind::Saml {
        a.extend(["--username".into(), p.username.clone()]);
    }
    for d in &p.trusted_certs {
        a.extend(["--trusted-cert".into(), d.clone()]);
    }
    if !p.set_dns {
        a.push("--no-dns".into());
    }
    if !p.set_routes {
        a.push("--no-routes".into());
    }
    if p.half_internet_routes {
        a.push("--half-internet-routes".into());
    }
    if p.can_stay_up() {
        a.extend(["--persistent".into(), RECONNECT_INTERVAL.to_string()]);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::profile::{sample, AuthKind};

    #[test]
    fn saml_args_skip_username() {
        let mut p = sample();
        p.username = "ignorado".into();
        assert_eq!(args(&p), ["connect", "--host", "vpn.ex.com", "--port", "10443"]);
    }

    #[test]
    fn password_args() {
        let mut p = sample();
        p.auth = AuthKind::Password;
        p.username = "maria".into();
        p.realm = "colab".into();
        p.set_dns = false;
        p.half_internet_routes = true;
        p.always_up = true;
        assert_eq!(
            args(&p).join(" "),
            "connect --host vpn.ex.com --port 10443 --realm colab --username maria --no-dns --half-internet-routes --persistent 10"
        );
    }

    #[test]
    fn secrets_go_base64_one_per_line() {
        let s = Secrets {
            password: Some("se nha\nx".into()),
            otp: Some("123456".into()),
            cert_pem: Some(b"-----BEGIN CERTIFICATE-----".to_vec()),
            ..Default::default()
        };
        let block = s.stdin_block();
        let lines: Vec<&str> = block.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], format!("password {}", STANDARD.encode("se nha\nx")));
        assert_eq!(lines[1], format!("otp {}", STANDARD.encode("123456")));
        assert!(lines[2].starts_with("cert "));
        assert_eq!(lines[3], "end");
    }
}
