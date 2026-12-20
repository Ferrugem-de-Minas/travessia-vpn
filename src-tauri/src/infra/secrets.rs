//! Senhas no cofre do sistema (GNOME Keyring, KWallet), nunca no disco do app.

#[derive(Clone, Copy)]
pub enum SecretKind {
    /// Senha da VPN.
    Password,
    /// Passphrase da chave privada do certificado.
    Passphrase,
}

impl SecretKind {
    fn tag(self) -> &'static str {
        match self {
            SecretKind::Password => "password",
            SecretKind::Passphrase => "passphrase",
        }
    }
}

pub struct SecretStore {
    service: String,
}

impl SecretStore {
    pub fn new(service: &str) -> Self {
        SecretStore { service: service.into() }
    }

    fn entry(&self, profile: &str, kind: SecretKind) -> Result<keyring::Entry, String> {
        keyring::Entry::new(&self.service, &format!("{}:{profile}", kind.tag())).map_err(friendly)
    }

    pub fn get(&self, profile: &str, kind: SecretKind) -> Option<String> {
        self.entry(profile, kind).ok()?.get_password().ok()
    }

    pub fn has(&self, profile: &str, kind: SecretKind) -> bool {
        self.get(profile, kind).is_some()
    }

    pub fn set(&self, profile: &str, kind: SecretKind, secret: &str) -> Result<(), String> {
        self.entry(profile, kind)?.set_password(secret).map_err(friendly)
    }

    pub fn forget(&self, profile: &str) {
        for kind in [SecretKind::Password, SecretKind::Passphrase] {
            if let Ok(e) = self.entry(profile, kind) {
                let _ = e.delete_credential();
            }
        }
    }
}

fn friendly(e: keyring::Error) -> String {
    match e {
        keyring::Error::NoDefaultStore | keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_) => crate::trf!(
            "Nenhum cofre de senhas disponível ({e}). Ative o GNOME Keyring ou o KWallet, ou desmarque \"Guardar senha\".", "No password vault available ({e}). Enable GNOME Keyring or KWallet, or uncheck \"Save password\"."
        ),
        other => other.to_string(),
    }
}
