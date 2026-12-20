//! Ícone na bandeja: mostra o estado e conecta ou desconecta sem abrir a janela.

use crate::domain::status::State;
use crate::AppState;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

const TRAY_ID: &str = "main";
const ICON_ON: &[u8] = include_bytes!("../icons/tray-on.png");
const ICON_OFF: &[u8] = include_bytes!("../icons/tray-off.png");

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(Image::from_bytes(ICON_OFF)?)
        .tooltip(crate::i18n::tr("Travessia: desconectado", "Travessia: disconnected"))
        .menu(&build_menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            match id {
                "open" => show_main(app),
                "quit" => app.exit(0),
                "disconnect" => {
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let st = app.state::<AppState>();
                        st.vpn.disconnect(&app).await;
                    });
                }
                _ => {
                    if let Some(profile) = id.strip_prefix("connect:") {
                        crate::commands::connect_or_ask(app, profile);
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let state = app.state::<AppState>();
    let status = state.vpn.status();
    let profiles = state.profiles.list();
    let name_of = |id: &Option<String>| {
        id.as_ref().and_then(|id| profiles.iter().find(|p| &p.id == id)).map(|p| p.name.clone()).unwrap_or_default()
    };
    let menu = Menu::new(app)?;
    let headline = match status.state {
        State::Connected => crate::trf!("Conectado: {}", "Connected: {}", name_of(&status.profile_id)),
        State::Idle => crate::i18n::tr("Desconectado", "Disconnected").to_string(),
        State::Error => crate::i18n::tr("Não conectado", "Not connected").to_string(),
        _ => status.message.clone(),
    };
    menu.append(&MenuItem::with_id(app, "status", headline, false, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    if status.state.is_free() {
        for p in &profiles {
            menu.append(&MenuItem::with_id(app, format!("connect:{}", p.id), crate::trf!("Conectar: {}", "Connect: {}", p.name), true, None::<&str>)?)?;
        }
        if profiles.is_empty() {
            menu.append(&MenuItem::with_id(app, "none", crate::i18n::tr("Nenhum perfil", "No profiles"), false, None::<&str>)?)?;
        }
    } else {
        let label = if status.state == State::Connected { crate::i18n::tr("Desconectar", "Disconnect") } else { crate::i18n::tr("Cancelar", "Cancel") };
        menu.append(&MenuItem::with_id(app, "disconnect", label, true, None::<&str>)?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "open", crate::i18n::tr("Abrir o Travessia", "Open Travessia"), true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "quit", crate::i18n::tr("Sair (desconecta)", "Quit (disconnects)"), true, None::<&str>)?)?;
    Ok(menu)
}

/// Atualiza ícone, dica e menu. Chamado a cada mudança de estado ou de perfis.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    let status = app.state::<AppState>().vpn.status();
    let on = status.state == State::Connected;
    if let Ok(icon) = Image::from_bytes(if on { ICON_ON } else { ICON_OFF }) {
        let _ = tray.set_icon(Some(icon));
    }
    let tip = match (&status.state, &status.ip) {
        (State::Connected, Some(ip)) => crate::trf!("Travessia: conectado ({ip})", "Travessia: connected ({ip})"),
        (State::Connected, None) => crate::i18n::tr("Travessia: conectado", "Travessia: connected").into(),
        (State::Idle, _) => crate::i18n::tr("Travessia: desconectado", "Travessia: disconnected").into(),
        _ => format!("Travessia: {}", status.message),
    };
    let _ = tray.set_tooltip(Some(tip));
    if let Ok(menu) = build_menu(app) {
        let _ = tray.set_menu(Some(menu));
    }
}
