//! Perfil de conexão e suas regras de validação.

use serde::{Deserialize, Serialize};

/// Como o usuário prova quem é para o gateway.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AuthKind {
    /// Login único da empresa (SAML/SSO) no navegador.
    #[default]
    Saml,
    /// Usuário e senha da VPN, com código de 2 fatores opcional.
    Password,
    /// Certificado de cliente (arquivos PEM), com usuário e senha opcionais.
    Certificate,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LoginMode {
    /// Abre o navegador padrão do sistema; o FortiGate redireciona para 127.0.0.1:<saml_port>.
    #[default]
    System,
    /// Abre uma janela do próprio app e lê o cookie SVPNCOOKIE ao final do login.
    Embedded,
}

fn default_port() -> u16 {
    443
}
fn default_saml_port() -> u16 {
    8020
}
fn default_true() -> bool {
    true
}

/// Os campos novos têm `default` para os perfis salvos por versões antigas continuarem abrindo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub realm: String,
    #[serde(default)]
    pub auth: AuthKind,
    #[serde(default)]
    pub username: String,
    /// Pede um código de 2 fatores (FortiToken, e-mail, SMS) a cada conexão.
    #[serde(default)]
    pub ask_otp: bool,
    #[serde(default)]
    pub cert_path: String,
    #[serde(default)]
    pub key_path: String,
    #[serde(default)]
    pub login_mode: LoginMode,
    #[serde(default = "default_saml_port")]
    pub saml_port: u16,
    #[serde(default)]
    pub trusted_certs: Vec<String>,
    #[serde(default = "default_true")]
    pub set_dns: bool,
    #[serde(default = "default_true")]
    pub set_routes: bool,
    /// Rotas 0.0.0.0/1 e 128.0.0.0/1: todo o tráfego passa pela VPN sem apagar a rota padrão.
    #[serde(default)]
    pub half_internet_routes: bool,
    /// Reconecta sozinho se o túnel cair.
    #[serde(default)]
    pub always_up: bool,
    /// Espaço isolado: a VPN vale só para os programas abertos nela; o resto do computador não muda.
    #[serde(default)]
    pub isolated: bool,
    /// No espaço isolado, o que não é da empresa sai pela internet normal.
    #[serde(default = "default_true")]
    pub direct_internet: bool,
    /// DNS dividido: só os domínios da empresa perguntam ao DNS da VPN.
    #[serde(default)]
    pub split_dns: bool,
    #[serde(default)]
    pub dns_domains: Vec<String>,
    /// Quantas horas o gateway deixa uma sessão aberta (0 = não avisar antes de acabar).
    #[serde(default)]
    pub session_hours: u32,
}

/// Segundos entre tentativas quando "sempre conectado" está ligado.
pub const RECONNECT_INTERVAL: u32 = 10;

impl Profile {
    /// Normaliza o que o usuário digitou (espaços, maiúsculas, `:` nas impressões digitais).
    pub fn normalized(mut self) -> Self {
        self.host = self.host.trim().to_lowercase();
        self.name = self.name.trim().to_string();
        self.realm = self.realm.trim().to_string();
        self.username = self.username.trim().to_string();
        self.cert_path = self.cert_path.trim().to_string();
        self.key_path = self.key_path.trim().to_string();
        let mut certs: Vec<String> = self
            .trusted_certs
            .iter()
            .map(|d| d.trim().to_lowercase().replace(':', ""))
            .filter(|d| !d.is_empty())
            .collect();
        certs.dedup();
        self.trusted_certs = certs;
        let mut domains: Vec<String> = self
            .dns_domains
            .iter()
            .map(|d| d.trim().trim_start_matches(['~', '*', '.']).trim_end_matches('.').to_lowercase())
            .filter(|d| !d.is_empty())
            .collect();
        domains.sort();
        domains.dedup();
        self.dns_domains = domains;
        self
    }

    /// Confere os campos antes de salvar ou conectar. O helper, que roda como root, valida de novo.
    pub fn validate(&self) -> Result<(), String> {
        if self.name.is_empty() {
            return Err(crate::i18n::tr("Dê um nome ao perfil.", "Give the profile a name.").into());
        }
        if !is_valid_host(&self.host) {
            return Err(crate::i18n::tr("Endereço do gateway inválido. Use só o nome ou IP, sem https:// e sem porta.", "Invalid gateway address. Use only the name or IP, without https:// or a port.").into());
        }
        if self.port == 0 {
            return Err(crate::i18n::tr("Porta do gateway inválida.", "Invalid gateway port.").into());
        }
        if !self.realm.is_empty() && !is_valid_realm(&self.realm) {
            return Err(crate::i18n::tr("Realm inválido. Use letras, números, ponto, hífen, sublinhado ou @.", "Invalid realm. Use letters, numbers, dots, hyphens, underscores or @.").into());
        }
        if !self.username.is_empty() && !is_valid_username(&self.username) {
            return Err(crate::i18n::tr("Usuário inválido. Use letras, números e . _ @ + - \\", "Invalid username. Use letters, numbers and . _ @ + - \\").into());
        }
        match self.auth {
            AuthKind::Saml => {
                if self.saml_port < 1024 {
                    return Err(crate::i18n::tr("A porta de retorno do SAML precisa ser 1024 ou maior (o padrão é 8020).", "The SAML callback port must be 1024 or higher (the default is 8020).").into());
                }
            }
            AuthKind::Password => {
                if self.username.is_empty() {
                    return Err(crate::i18n::tr("Informe o usuário da VPN.", "Enter the VPN username.").into());
                }
            }
            AuthKind::Certificate => {
                if !is_absolute(&self.cert_path) || !is_absolute(&self.key_path) {
                    return Err(crate::i18n::tr("Escolha o arquivo do certificado e o da chave privada.", "Choose the certificate file and the private key file.").into());
                }
            }
        }
        for d in &self.trusted_certs {
            if !is_valid_digest(d) {
                return Err(crate::trf!("Impressão digital de certificado inválida: {d}", "Invalid certificate fingerprint: {d}"));
            }
        }
        if self.dns_domains.len() > 32 {
            return Err(crate::i18n::tr("São no máximo 32 domínios da empresa.", "There can be at most 32 company domains.").into());
        }
        if let Some(d) = self.dns_domains.iter().find(|d| !is_valid_host(d)) {
            return Err(crate::trf!("Domínio inválido: {d}", "Invalid domain: {d}"));
        }
        if self.session_hours > 168 {
            return Err(crate::i18n::tr("A duração da sessão vai de 0 a 168 horas.", "The session length goes from 0 to 168 hours.").into());
        }
        Ok(())
    }

    /// Nome curto e estável do espaço isolado deste perfil (o helper só aceita letras e números).
    pub fn space_id(&self) -> String {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(self.id.as_bytes()))[..10].to_string()
    }

    /// O openfortivpn só consegue reconectar sozinho quando não precisa de um código novo.
    pub fn can_stay_up(&self) -> bool {
        self.always_up && !self.ask_otp
    }
}

fn is_absolute(p: &str) -> bool {
    std::path::Path::new(p).is_absolute()
}

pub fn is_valid_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && !h.starts_with(['.', '-'])
        && !h.ends_with(['.', '-'])
}

pub fn is_valid_realm(r: &str) -> bool {
    r.len() <= 64 && r.chars().all(|c| c.is_ascii_alphanumeric() || "._@-".contains(c))
}

/// Aceita `usuario`, `usuario@empresa.com` e `DOMINIO\usuario`.
pub fn is_valid_username(u: &str) -> bool {
    !u.is_empty() && u.len() <= 128 && u.chars().all(|c| c.is_ascii_alphanumeric() || "._@+-\\".contains(c))
}

pub fn is_valid_digest(d: &str) -> bool {
    d.len() == 64 && d.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

#[cfg(test)]
pub fn sample() -> Profile {
    Profile {
        id: "p1".into(),
        name: "Empresa".into(),
        host: "vpn.ex.com".into(),
        port: 10443,
        realm: String::new(),
        auth: AuthKind::Saml,
        username: String::new(),
        ask_otp: false,
        cert_path: String::new(),
        key_path: String::new(),
        login_mode: LoginMode::System,
        saml_port: 8020,
        trusted_certs: vec![],
        set_dns: true,
        set_routes: true,
        half_internet_routes: false,
        always_up: false,
        isolated: false,
        direct_internet: true,
        split_dns: false,
        dns_domains: vec![],
        session_hours: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_validation() {
        assert!(is_valid_host("vpn.empresa.com.br"));
        assert!(is_valid_host("10.0.0.1"));
        assert!(!is_valid_host("https://vpn.empresa.com"));
        assert!(!is_valid_host("vpn.empresa.com:443"));
        assert!(!is_valid_host("vpn;rm -rf"));
        assert!(!is_valid_host(""));
    }

    #[test]
    fn username_validation() {
        assert!(is_valid_username("maria.silva"));
        assert!(is_valid_username("maria@empresa.com.br"));
        assert!(is_valid_username("EMPRESA\\maria"));
        assert!(!is_valid_username("maria silva"));
        assert!(!is_valid_username("maria\nx"));
        assert!(!is_valid_username("$(id)"));
    }

    #[test]
    fn digest_validation() {
        assert!(is_valid_digest(&"a".repeat(64)));
        assert!(!is_valid_digest(&"A".repeat(64)));
        assert!(!is_valid_digest("abc"));
    }

    #[test]
    fn reads_profiles_from_older_versions() {
        let old = r#"{"id":"x","name":"VPN","host":"vpn.ex.com","port":443,"realm":"","saml_port":8020,
            "trusted_certs":[],"login_mode":"system","set_dns":true,"set_routes":true}"#;
        let p: Profile = serde_json::from_str(old).unwrap();
        assert_eq!(p.auth, AuthKind::Saml);
        assert!(!p.always_up);
        assert!(!p.isolated && p.direct_internet && !p.split_dns);
        assert!(p.validate().is_ok());
    }

    #[test]
    fn rules_per_auth_kind() {
        let mut p = sample();
        p.auth = AuthKind::Password;
        assert!(p.validate().is_err(), "senha sem usuário");
        p.username = "maria".into();
        assert!(p.validate().is_ok());
        p.auth = AuthKind::Certificate;
        assert!(p.validate().is_err(), "certificado sem arquivos");
        p.cert_path = "/home/maria/vpn.crt".into();
        p.key_path = "/home/maria/vpn.key".into();
        assert!(p.validate().is_ok());
    }

    #[test]
    fn normalizes_input() {
        let mut p = sample();
        p.host = "  VPN.Ex.com ".into();
        p.trusted_certs = vec![format!(" {} ", "AB:".repeat(32).trim_end_matches(':'))];
        p.dns_domains = vec!["*.Corp.Ex.com ".into(), "~corp.ex.com".into(), "".into()];
        let p = p.normalized();
        assert_eq!(p.dns_domains, ["corp.ex.com"]);
        assert!(p.space_id().len() <= 12);
        assert_eq!(p.host, "vpn.ex.com");
        assert_eq!(p.trusted_certs[0], "ab".repeat(32));
    }

    #[test]
    fn otp_prevents_staying_up() {
        let mut p = sample();
        p.always_up = true;
        assert!(p.can_stay_up());
        p.ask_otp = true;
        assert!(!p.can_stay_up());
    }
}
