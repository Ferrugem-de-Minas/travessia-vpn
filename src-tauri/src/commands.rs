//! Comandos chamados pela interface. Só traduzem: a lógica fica em `domain`, `infra` e `vpn`.

use crate::domain::profile::{AuthKind, Profile};
use crate::domain::settings::Settings;
use crate::domain::status::Status;
use crate::infra::environment::{self, Environment};
use crate::infra::secrets::SecretKind;
use crate::infra::traffic::Traffic;
use crate::vpn::diagnose::Step;
use crate::vpn::helper::Secrets;
use crate::vpn::launch::{self, DesktopApp, Target};
use crate::vpn::space;
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;

type Res<T> = Result<T, String>;

#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>) -> Vec<Profile> {
    state.profiles.list()
}

#[tauri::command]
pub fn save_profile(app: AppHandle, state: State<'_, AppState>, profile: Profile) -> Res<Profile> {
    let saved = state.profiles.upsert(profile)?;
    crate::tray::refresh(&app);
    Ok(saved)
}

#[tauri::command]
pub fn delete_profile(app: AppHandle, state: State<'_, AppState>, id: String) -> Res<()> {
    if !state.vpn.status(&id).state.is_free() {
        return Err(crate::i18n::tr("Desconecte antes de apagar este perfil.", "Disconnect before deleting this profile.").into());
    }
    state.profiles.delete(&id)?;
    state.secrets.forget(&id);
    state.vpn.forget(&id);
    let mut s = state.settings.get();
    if s.auto_connect_id.as_deref() == Some(&id) {
        s.auto_connect_id = None;
        state.settings.save(&s)?;
    }
    crate::tray::refresh(&app);
    Ok(())
}

/// Marca um certificado como confiável no perfil (depois que o usuário conferiu a impressão digital).
#[tauri::command]
pub fn trust_certificate(state: State<'_, AppState>, id: String, digest: String) -> Res<Profile> {
    let digest = digest.trim().to_lowercase();
    if !crate::domain::profile::is_valid_digest(&digest) {
        return Err(crate::i18n::tr("Impressão digital inválida.", "Invalid fingerprint.").into());
    }
    let mut p = state.profiles.get(&id).ok_or(crate::i18n::tr("Perfil não encontrado.", "Profile not found."))?;
    if !p.trusted_certs.contains(&digest) {
        p.trusted_certs.push(digest);
    }
    state.profiles.upsert(p)
}

/// O que o usuário digitou na hora de conectar. Vazio = usar o que está guardado no cofre.
#[derive(Debug, Default, Deserialize)]
pub struct Credentials {
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub otp: Option<String>,
    #[serde(default)]
    pub passphrase: Option<String>,
    /// Guardar a senha/passphrase digitada no cofre do sistema.
    #[serde(default)]
    pub remember: bool,
}

fn non_empty(s: Option<String>) -> Option<String> {
    s.filter(|v| !v.is_empty())
}

/// Lê um arquivo PEM como o usuário (o helper com root nunca abre caminhos escolhidos aqui).
fn read_pem(path: &str, what: &str) -> Res<Vec<u8>> {
    let data = std::fs::read(path).map_err(|e| crate::trf!("Não consegui ler o arquivo do {what} ({path}): {e}", "Couldn't read the {what} file ({path}): {e}"))?;
    if data.len() > 64 * 1024 || !data.windows(10).any(|w| w == b"-----BEGIN") {
        return Err(crate::trf!("O arquivo do {what} não parece um PEM ({path}).", "The {what} file doesn't look like a PEM ({path})."));
    }
    Ok(data)
}

/// Junta as credenciais do perfil: as digitadas agora ou as guardadas no cofre.
fn resolve(state: &AppState, p: &Profile, c: Credentials) -> Res<Secrets> {
    let mut s = Secrets::default();
    if p.auth == AuthKind::Saml {
        return Ok(s);
    }
    let typed = non_empty(c.password);
    if let Some(pw) = &typed {
        if c.remember {
            state.secrets.set(&p.id, SecretKind::Password, pw)?;
        }
    }
    s.password = typed.or_else(|| state.secrets.get(&p.id, SecretKind::Password));
    if p.auth == AuthKind::Password && s.password.is_none() {
        return Err(crate::i18n::tr("Digite a senha da VPN.", "Enter the VPN password.").into());
    }
    if p.ask_otp {
        s.otp = Some(non_empty(c.otp).ok_or(crate::i18n::tr("Digite o código de verificação.", "Enter the verification code."))?);
    }
    if p.auth == AuthKind::Certificate {
        s.cert_pem = Some(read_pem(&p.cert_path, crate::i18n::tr("certificado", "certificate"))?);
        s.key_pem = Some(read_pem(&p.key_path, crate::i18n::tr("chave privada", "private key"))?);
        let typed = non_empty(c.passphrase);
        if let Some(pp) = &typed {
            if c.remember {
                state.secrets.set(&p.id, SecretKind::Passphrase, pp)?;
            }
        }
        s.pem_passphrase = typed.or_else(|| state.secrets.get(&p.id, SecretKind::Passphrase));
    }
    Ok(s)
}

#[tauri::command]
pub fn connect(app: AppHandle, state: State<'_, AppState>, id: String, credentials: Option<Credentials>) -> Res<()> {
    let p = state.profiles.get(&id).ok_or(crate::i18n::tr("Perfil não encontrado.", "Profile not found."))?;
    let secrets = resolve(&state, &p, credentials.unwrap_or_default())?;
    state.vpn.connect(app, p, secrets)
}

#[tauri::command]
pub fn disconnect(app: AppHandle, state: State<'_, AppState>, id: String) {
    state.vpn.disconnect(&app, &id);
}

#[tauri::command]
pub fn get_statuses(state: State<'_, AppState>) -> Vec<Status> {
    state.vpn.statuses()
}

#[tauri::command]
pub fn get_traffic(state: State<'_, AppState>, id: String) -> Option<Traffic> {
    state.vpn.traffic(&id)
}

fn profile(state: &AppState, id: &str) -> Res<Profile> {
    state.profiles.get(id).ok_or(crate::i18n::tr("Perfil não encontrado.", "Profile not found.").into())
}

/// Abre um programa no espaço isolado de um perfil conectado.
#[tauri::command]
pub async fn open_in_vpn(app: AppHandle, state: State<'_, AppState>, id: String, target: Target) -> Res<()> {
    let p = profile(&state, &id)?;
    state.vpn.open(&app, &p, target).await
}

/// Programas instalados que dá para abrir no espaço isolado.
#[tauri::command]
pub async fn list_apps() -> Vec<DesktopApp> {
    launch::list_apps()
}

/// Programas abertos agora no espaço isolado de um perfil.
#[tauri::command]
pub async fn space_programs(state: State<'_, AppState>, id: String) -> Res<Vec<String>> {
    Ok(space::programs(&profile(&state, &id)?.space_id()))
}

#[tauri::command]
pub async fn diagnose(state: State<'_, AppState>, id: String, target: String) -> Res<Vec<Step>> {
    let p = profile(&state, &id)?;
    state.vpn.diagnose(&p, &target).await
}

#[derive(Serialize)]
pub struct SavedSecrets {
    password: bool,
    passphrase: bool,
}

#[tauri::command]
pub fn saved_secrets(state: State<'_, AppState>, id: String) -> SavedSecrets {
    SavedSecrets {
        password: state.secrets.has(&id, SecretKind::Password),
        passphrase: state.secrets.has(&id, SecretKind::Passphrase),
    }
}

#[tauri::command]
pub fn forget_secrets(state: State<'_, AppState>, id: String) {
    state.secrets.forget(&id);
}

#[tauri::command]
pub fn check_environment() -> Environment {
    environment::check()
}

#[derive(Serialize)]
pub struct AppSettings {
    #[serde(flatten)]
    settings: Settings,
    launch_at_login: bool,
}

#[tauri::command]
pub fn get_settings(app: AppHandle, state: State<'_, AppState>) -> AppSettings {
    AppSettings { settings: state.settings.get(), launch_at_login: app.autolaunch().is_enabled().unwrap_or(false) }
}

#[tauri::command]
pub fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings, launch_at_login: bool) -> Res<()> {
    state.settings.save(&settings)?;
    let auto = app.autolaunch();
    let result = if launch_at_login { auto.enable() } else { auto.disable() };
    result.map_err(|e| crate::trf!("Não consegui mudar o início automático: {e}", "Couldn't change the automatic start setting: {e}"))
}

#[tauri::command]
pub fn export_profiles(state: State<'_, AppState>, path: PathBuf) -> Res<usize> {
    state.profiles.export(&path)
}

#[tauri::command]
pub fn import_profiles(app: AppHandle, state: State<'_, AppState>, path: PathBuf) -> Res<usize> {
    let n = state.profiles.import(&path)?;
    crate::tray::refresh(&app);
    Ok(n)
}

#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Conecta sozinho ao abrir, se houver um perfil escolhido e ele não precisar de nada digitado.
pub fn auto_connect(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(id) = state.settings.get().auto_connect_id else { return };
    let Some(p) = state.profiles.get(&id) else { return };
    if let Ok(secrets) = resolve(&state, &p, Credentials::default()) {
        let _ = state.vpn.connect(app.clone(), p, secrets);
    }
}

/// Usado pela bandeja: conecta se dá para conectar sem perguntar nada; senão abre a janela no perfil.
pub fn connect_or_ask(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    let Some(p) = state.profiles.get(id) else { return };
    match resolve(&state, &p, Credentials::default()) {
        Ok(secrets) => {
            let _ = state.vpn.connect(app.clone(), p, secrets);
        }
        Err(_) => {
            crate::tray::show_main(app);
            let _ = tauri::Emitter::emit(app, "select-profile", id);
        }
    }
}
