mod profiles;
mod saml;
mod tls;
mod vpn;

use profiles::{Profile, Store};
use serde::Serialize;
use tauri::{AppHandle, Manager, RunEvent, State};
use vpn::VpnManager;

struct AppState {
    store: Store,
    vpn: VpnManager,
}

#[tauri::command]
fn list_profiles(state: State<'_, AppState>) -> Vec<Profile> {
    state.store.load()
}

#[tauri::command]
fn save_profile(state: State<'_, AppState>, profile: Profile) -> Result<Profile, String> {
    state.store.upsert(profile)
}

#[tauri::command]
fn delete_profile(state: State<'_, AppState>, id: String) -> Result<(), String> {
    if state.vpn.status().profile_id.as_deref() == Some(&id)
        && !matches!(state.vpn.status().state, vpn::State::Idle | vpn::State::Error)
    {
        return Err("Desconecte antes de apagar este perfil.".into());
    }
    state.store.delete(&id)
}

/// Marca um certificado como confiável no perfil (depois que o usuário conferiu a impressão digital).
#[tauri::command]
fn trust_certificate(state: State<'_, AppState>, id: String, digest: String) -> Result<Profile, String> {
    let digest = digest.trim().to_lowercase();
    if !profiles::is_valid_digest(&digest) {
        return Err("Impressão digital inválida.".into());
    }
    let mut p = state.store.get(&id).ok_or("Perfil não encontrado.")?;
    if !p.trusted_certs.contains(&digest) {
        p.trusted_certs.push(digest);
    }
    state.store.upsert(p)
}

#[tauri::command]
fn connect(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    let p = state.store.get(&id).ok_or("Perfil não encontrado.")?;
    state.vpn.connect(app, p)
}

#[tauri::command]
async fn disconnect(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.vpn.disconnect(&app).await;
    Ok(())
}

#[tauri::command]
fn get_status(state: State<'_, AppState>) -> vpn::Status {
    state.vpn.status()
}

#[derive(Serialize)]
struct Environment {
    helper_path: String,
    helper_installed: bool,
    openfortivpn_version: Option<String>,
    pkexec_installed: bool,
}

/// Confere o que o app precisa no sistema, para avisar logo na abertura.
#[tauri::command]
fn check_environment() -> Environment {
    let helper = vpn::helper_path();
    let ofv = std::process::Command::new("openfortivpn")
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
            let v = s.trim().to_string();
            if v.is_empty() { None } else { Some(v) }
        });
    let pkexec = ["/usr/bin/pkexec", "/bin/pkexec"].iter().any(|p| std::path::Path::new(p).exists());
    Environment {
        helper_installed: std::path::Path::new(&helper).exists(),
        helper_path: helper,
        openfortivpn_version: ofv,
        pkexec_installed: pkexec,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            app.manage(AppState {
                store: Store::new(dir),
                vpn: VpnManager::new(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_profiles,
            save_profile,
            delete_profile,
            trust_certificate,
            connect,
            disconnect,
            get_status,
            check_environment
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Travessia");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            // Fechar o app derruba o túnel: o helper vê o fim da entrada e encerra o openfortivpn.
            if let Some(st) = handle.try_state::<AppState>() {
                st.vpn.shutdown_blocking();
            }
        }
    });
}

/// Teste de ponta a ponta do login SAML contra um gateway falso.
/// Rode com: TRAVESSIA_MOCK=127.0.0.1:10443 TRAVESSIA_MOCK_DIGEST=<sha256> cargo test e2e -- --ignored
#[cfg(test)]
mod e2e {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore]
    async fn saml_flow_against_mock_gateway() {
        let gw = std::env::var("TRAVESSIA_MOCK").expect("TRAVESSIA_MOCK");
        let digest = std::env::var("TRAVESSIA_MOCK_DIGEST").expect("TRAVESSIA_MOCK_DIGEST");
        let (host, port) = gw.split_once(':').unwrap();
        let port: u16 = port.parse().unwrap();

        // 1) Servidor local de retorno, como no app.
        let listener = saml::bind(8020).await.unwrap();
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let waiter = tokio::spawn(saml::wait_for_id(listener, rx));

        // 2) "Navegador": segue o redirecionamento do gateway até 127.0.0.1:8020.
        let url = format!("https://{host}:{port}/remote/saml/start?redirect=1");
        let out = tokio::process::Command::new("curl")
            .args(["-sk", "-L", "--noproxy", "*", "--max-time", "20", &url])
            .output()
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("Login recebido"));
        let id = waiter.await.unwrap().expect("id");
        assert_eq!(id, "TESTid-123");

        // 3) Sem confiar no certificado: tem que recusar e mostrar a impressão digital.
        let (h, i) = (host.to_string(), id.clone());
        let r = tokio::task::spawn_blocking(move || tls::exchange_saml_id(&h, port, &i, &[]))
            .await
            .unwrap();
        match r {
            Err(tls::ExchangeError::UntrustedCert(d)) => assert_eq!(d, digest),
            other => panic!("esperava UntrustedCert, veio {other:?}"),
        }

        // 4) Confiando no certificado: recebe o cookie.
        let (h, i, d) = (host.to_string(), id, vec![digest]);
        let cookie = tokio::task::spawn_blocking(move || tls::exchange_saml_id(&h, port, &i, &d))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(cookie, "FakeCookie%2Fabc==");
    }
}
