//! Lê a saída do openfortivpn (repassada pelo helper) e tira dela o estado do túnel.

use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// O openfortivpn começou a falar com o gateway.
    Started,
    /// Endereços recebidos: IP do túnel e servidores DNS.
    Addresses { ip: String, dns: Vec<String> },
    /// A interface do túnel subiu.
    Interface(String),
    /// Túnel pronto.
    Up,
    /// O túnel caiu e o openfortivpn vai tentar de novo (modo sempre conectado).
    Down,
}

#[derive(Default, Clone)]
pub struct Parsed {
    pub started: bool,
    pub was_up: bool,
    pub digest: Option<String>,
    pub last_error: Option<String>,
}

/// Linha `travessia-stats <recebidos> <enviados>` do helper, no espaço isolado.
pub fn stats(line: &str) -> Option<crate::infra::traffic::Traffic> {
    let (rx, tx) = line.strip_prefix("travessia-stats ")?.split_once(' ')?;
    Some(crate::infra::traffic::Traffic { rx_bytes: rx.parse().ok()?, tx_bytes: tx.parse().ok()? })
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

impl Parsed {
    pub fn feed(&mut self, line: &str) -> Option<Event> {
        static ADDR: OnceLock<Regex> = OnceLock::new();
        static CERT: OnceLock<Regex> = OnceLock::new();
        static IFACE: OnceLock<Regex> = OnceLock::new();
        let addr = re(&ADDR, r"Got addresses: \[([0-9.]+)\], ns \[([0-9., ]+)\]");
        let cert = re(&CERT, r"trusted-cert[ =]+([0-9a-f]{64})");
        let iface = re(&IFACE, r"Interface (ppp[0-9]+) is UP");

        if let Some(c) = cert.captures(line) {
            self.digest = Some(c[1].to_string());
        }
        if let Some(msg) = friendly_error(line) {
            self.last_error = Some(msg);
        } else if let Some(rest) = line.strip_prefix("ERROR:") {
            let rest = rest.trim();
            if !rest.is_empty() && !rest.contains("trusted-cert") {
                self.last_error = Some(rest.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("travessia-helper: ") {
            if rest.starts_with("não") || rest.contains("inválid") || rest.contains("precisa") || rest.starts_with("falta") {
                self.last_error = Some(rest.to_string());
            }
        }

        if let Some(c) = addr.captures(line) {
            let dns = c[2].split(',').map(str::trim).filter(|d| !d.is_empty() && *d != "0.0.0.0").map(String::from).collect();
            return Some(Event::Addresses { ip: c[1].to_string(), dns });
        }
        if let Some(c) = iface.captures(line) {
            return Some(Event::Interface(c[1].to_string()));
        }
        if line.contains("Tunnel is up and running") {
            self.was_up = true;
            return Some(Event::Up);
        }
        if self.was_up && (line.contains("Closed connection to gateway") || line.contains("reconnect")) {
            return Some(Event::Down);
        }
        if !self.started && (line.starts_with("INFO:") || line.starts_with("WARN:") || line.starts_with("ERROR:")) {
            self.started = true;
            return Some(Event::Started);
        }
        None
    }
}

/// Traduz as falhas mais comuns para algo que o usuário entende.
fn friendly_error(line: &str) -> Option<String> {
    let l = line.to_lowercase();
    if l.contains("vpn authentication failed") || l.contains("could not authenticate to gateway") {
        return Some(crate::i18n::tr("O gateway recusou o login. Confira o usuário, a senha e o código de verificação.", "The gateway refused the login. Check the username, password and verification code.").into());
    }
    if l.contains("otp") && (l.contains("no otp") || l.contains("not specified") || l.contains("missing")) {
        return Some(crate::i18n::tr("O gateway pediu um código de verificação (2 fatores). Ative \"Pedir código\" no perfil.", "The gateway asked for a verification code (two-factor). Turn on \"Ask for a code\" in the profile.").into());
    }
    if l.contains("permission denied (publickey)") || l.contains("bad decrypt") || l.contains("pem_read") {
        return Some(crate::i18n::tr("Não consegui abrir a chave do certificado. Confira o arquivo e a passphrase.", "Couldn't open the certificate key. Check the file and the passphrase.").into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_a_connection() {
        let mut p = Parsed::default();
        assert_eq!(p.feed("INFO:   Connected to gateway."), Some(Event::Started));
        assert_eq!(
            p.feed("INFO:   Got addresses: [10.212.134.200], ns [10.0.0.53, 0.0.0.0]"),
            Some(Event::Addresses { ip: "10.212.134.200".into(), dns: vec!["10.0.0.53".into()] })
        );
        assert_eq!(p.feed("INFO:   Interface ppp0 is UP."), Some(Event::Interface("ppp0".into())));
        assert_eq!(p.feed("INFO:   Tunnel is up and running."), Some(Event::Up));
        assert_eq!(p.feed("INFO:   Closed connection to gateway."), Some(Event::Down));
    }

    #[test]
    fn reads_helper_counters() {
        assert_eq!(stats("travessia-stats 12 34").map(|t| (t.rx_bytes, t.tx_bytes)), Some((12, 34)));
        assert!(stats("travessia-stats x").is_none());
        assert!(stats("INFO:   x").is_none());
    }

    #[test]
    fn keeps_certificate_digest() {
        let mut p = Parsed::default();
        let d = "a".repeat(64);
        p.feed(&format!("ERROR:      --trusted-cert {d}"));
        assert_eq!(p.digest.as_deref(), Some(d.as_str()));
        assert_eq!(p.last_error, None);
    }

    #[test]
    fn explains_common_failures() {
        let mut p = Parsed::default();
        p.feed("ERROR:  VPN authentication failed.");
        assert!(p.last_error.unwrap().contains("recusou o login"));
        let mut p = Parsed::default();
        p.feed("ERROR:  No OTP specified");
        assert!(p.last_error.unwrap().contains("código de verificação"));
    }
}
