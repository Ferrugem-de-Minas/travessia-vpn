//! Perfis de conexão salvos em ~/.config/app.travessia.vpn/profiles.json

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LoginMode {
    #[default]
    /// Abre o navegador padrão do sistema; o FortiGate redireciona para 127.0.0.1:<saml_port>.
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub realm: String,
    #[serde(default = "default_saml_port")]
    pub saml_port: u16,
    #[serde(default)]
    pub trusted_certs: Vec<String>,
    #[serde(default)]
    pub login_mode: LoginMode,
    #[serde(default = "default_true")]
    pub set_dns: bool,
    #[serde(default = "default_true")]
    pub set_routes: bool,
}

impl Profile {
    /// Confere os campos antes de salvar ou conectar. O helper com root valida de novo.
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Dê um nome ao perfil.".into());
        }
        if !is_valid_host(&self.host) {
            return Err("Endereço do gateway inválido. Use só o nome ou IP, sem https:// e sem porta.".into());
        }
        if self.port == 0 {
            return Err("Porta do gateway inválida.".into());
        }
        if self.saml_port < 1024 {
            return Err("A porta de retorno do SAML precisa ser 1024 ou maior (o padrão é 8020).".into());
        }
        if !self.realm.is_empty() && !is_valid_realm(&self.realm) {
            return Err("Realm inválido. Use letras, números, ponto, hífen, sublinhado ou @.".into());
        }
        for d in &self.trusted_certs {
            if !is_valid_digest(d) {
                return Err(format!("Impressão digital de certificado inválida: {d}"));
            }
        }
        Ok(())
    }
}

pub fn is_valid_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && !h.starts_with(['.', '-'])
        && !h.ends_with(['.', '-'])
}

pub fn is_valid_realm(r: &str) -> bool {
    r.len() <= 64
        && r.chars().all(|c| c.is_ascii_alphanumeric() || "._@-".contains(c))
}

pub fn is_valid_digest(d: &str) -> bool {
    d.len() == 64 && d.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Store { path: dir.join("profiles.json") }
    }

    pub fn load(&self) -> Vec<Profile> {
        match fs::read_to_string(&self.path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    pub fn save_all(&self, list: &[Profile]) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let data = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
        fs::write(&tmp, data).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &self.path).map_err(|e| e.to_string())
    }

    pub fn upsert(&self, mut p: Profile) -> Result<Profile, String> {
        p.host = p.host.trim().to_lowercase();
        p.name = p.name.trim().to_string();
        p.realm = p.realm.trim().to_string();
        p.trusted_certs = p
            .trusted_certs
            .iter()
            .map(|d| d.trim().to_lowercase().replace(':', ""))
            .filter(|d| !d.is_empty())
            .collect();
        p.trusted_certs.dedup();
        p.validate()?;
        if p.id.is_empty() {
            p.id = uuid::Uuid::new_v4().to_string();
        }
        let mut list = self.load();
        match list.iter_mut().find(|x| x.id == p.id) {
            Some(slot) => *slot = p.clone(),
            None => list.push(p.clone()),
        }
        self.save_all(&list)?;
        Ok(p)
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        let mut list = self.load();
        list.retain(|p| p.id != id);
        self.save_all(&list)
    }

    pub fn get(&self, id: &str) -> Option<Profile> {
        self.load().into_iter().find(|p| p.id == id)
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
    fn digest_validation() {
        assert!(is_valid_digest(&"a".repeat(64)));
        assert!(!is_valid_digest(&"A".repeat(64)));
        assert!(!is_valid_digest("abc"));
    }
}
