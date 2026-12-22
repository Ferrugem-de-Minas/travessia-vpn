//! O que o app precisa no sistema: openfortivpn, pkexec e o helper com a versão certa do protocolo.

use crate::vpn::helper;
use serde::Serialize;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Serialize)]
pub struct Environment {
    pub helper_path: String,
    pub helper_installed: bool,
    /// Versão do protocolo que o helper instalado fala (None = antigo, sem o comando `version`).
    pub helper_protocol: Option<u32>,
    pub helper_outdated: bool,
    pub openfortivpn_version: Option<String>,
    pub pkexec_installed: bool,
    /// Dá internet normal ao espaço isolado.
    pub slirp4netns_installed: bool,
}

pub fn check() -> Environment {
    let path = helper::path();
    let installed = Path::new(&path).exists();
    let protocol = if installed { helper::installed_protocol(&path) } else { None };
    let ofv = Command::new("openfortivpn").arg("--version").output().ok().and_then(|o| {
        let s = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
        let v = s.trim().to_string();
        (!v.is_empty()).then_some(v)
    });
    Environment {
        helper_installed: installed,
        helper_outdated: installed && protocol != Some(helper::PROTOCOL),
        helper_protocol: protocol,
        helper_path: path,
        openfortivpn_version: ofv,
        pkexec_installed: ["/usr/bin/pkexec", "/bin/pkexec"].iter().any(|p| Path::new(p).exists()),
        slirp4netns_installed: Path::new("/usr/bin/slirp4netns").exists(),
    }
}
