//! Travessia: cliente para a SSL VPN de FortiGate.
//!
//! Camadas, de dentro para fora:
//! - `domain`   tipos e regras puras (perfil, estado, preferências)
//! - `infra`    arquivos, cofre de senhas, /sys e programas instalados
//! - `vpn`      login SAML, troca do cookie, protocolo do helper e ciclo da conexão
//! - `commands` o que a interface pode chamar
//! - `tray`, `updater` e este arquivo: a montagem do app

mod commands;
mod domain;
mod i18n;
mod infra;
pub mod mcp;
mod tray;
mod updater;
mod vpn;

use domain::status::{State, Status};
use infra::secrets::SecretStore;
use infra::store::{ProfileStore, SettingsStore};
use std::sync::Arc;
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_notification::NotificationExt;
use vpn::VpnManager;

/// Argumento do início automático: abre direto na bandeja.
pub const MINIMIZED_ARG: &str = "--minimized";

pub struct AppState {
    pub profiles: ProfileStore,
    pub settings: SettingsStore,
    pub secrets: SecretStore,
    pub vpn: VpnManager,
}

/// Cada mudança de estado atualiza a bandeja e, se for o caso, avisa o usuário.
fn on_status(app: &AppHandle, old: &Status, new: &Status) {
    tray::refresh(app);
    let state = app.state::<AppState>();
    if !state.settings.get().notifications || old.state == new.state {
        return;
    }
    let name = new
        .profile_id
        .as_ref()
        .or(old.profile_id.as_ref())
        .and_then(|id| state.profiles.get(id))
        .map(|p| p.name)
        .unwrap_or_else(|| "VPN".into());
    let (title, body) = match (old.state, new.state) {
        (State::Reconnecting, State::Connected) => (format!("{name}: reconectado"), new.ip.clone().unwrap_or_default()),
        (_, State::Connected) => (crate::trf!("Conectado a {name}", "Connected to {name}"), new.ip.as_ref().map(|ip| crate::trf!("IP na VPN: {ip}", "VPN IP: {ip}")).unwrap_or_default()),
        (State::Connected, State::Reconnecting) => (crate::trf!("{name}: a conexão caiu", "{name}: the connection dropped"), crate::i18n::tr("Tentando reconectar...", "Trying to reconnect...").into()),
        (State::Connected | State::Reconnecting, State::Error) => (crate::trf!("{name}: a VPN caiu", "{name}: the VPN dropped"), new.message.clone()),
        _ => return,
    };
    let _ = app.notification().builder().title(title).body(body).show();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        // Primeiro plugin: abrir o app de novo só mostra a janela (duas instâncias brigariam pela VPN).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_main(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![MINIMIZED_ARG])))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            let handle = app.handle().clone();
            let settings = SettingsStore::new(&dir);
            let minimized = settings.get().start_minimized || std::env::args().any(|a| a == MINIMIZED_ARG);
            app.manage(AppState {
                profiles: ProfileStore::new(&dir),
                settings,
                secrets: SecretStore::new("app.travessia.vpn"),
                vpn: VpnManager::new(Arc::new(on_status)),
            });
            app.manage(mcp::McpState::default());
            mcp::start(&handle);
            tray::create(&handle)?;
            if !minimized {
                tray::show_main(&handle);
            }
            updater::start(&handle);
            commands::auto_connect(&handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Com "fechar para a bandeja", fechar a janela só esconde: a VPN continua.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && window.app_handle().state::<AppState>().settings.get().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_profiles,
            commands::save_profile,
            commands::delete_profile,
            commands::trust_certificate,
            commands::connect,
            commands::disconnect,
            commands::get_status,
            commands::get_traffic,
            commands::saved_secrets,
            commands::forget_secrets,
            commands::check_environment,
            commands::get_settings,
            commands::save_settings,
            commands::export_profiles,
            commands::import_profiles,
            commands::app_version,
            mcp::mcp_command,
            mcp::mcp_attention,
            mcp::mcp_ready,
            mcp::mcp_reply,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Travessia");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            mcp::stop();
            // Sair derruba o túnel: o helper vê o fim da entrada e encerra o openfortivpn.
            if let Some(st) = handle.try_state::<AppState>() {
                st.vpn.shutdown_blocking();
            }
            updater::install_on_exit(handle);
        }
    });
}
