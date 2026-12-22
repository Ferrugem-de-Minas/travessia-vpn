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
                _ => {
                    if let Some(profile) = id.strip_prefix("disconnect:") {
                        app.state::<AppState>().vpn.disconnect(app, profile);
                    } else if let Some(profile) = id.strip_prefix("connect:") {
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

fn connected_names(state: &AppState) -> Vec<String> {
    state.profiles.list().into_iter().filter(|p| state.vpn.status(&p.id).state == State::Connected).map(|p| p.name).collect()
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let state = app.state::<AppState>();
    let profiles = state.profiles.list();
    let menu = Menu::new(app)?;
    let on: Vec<String> = connected_names(&state);
    let headline = match on.len() {
        0 => crate::i18n::tr("Desconectado", "Disconnected").to_string(),
        _ => crate::trf!("Conectado: {}", "Connected: {}", on.join(", ")),
    };
    menu.append(&MenuItem::with_id(app, "status", headline, false, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    for p in &profiles {
        let status = state.vpn.status(&p.id);
        let (action, label) = match status.state {
            s if s.is_free() => ("connect", crate::trf!("Conectar: {}", "Connect: {}", p.name)),
            State::Connected | State::Reconnecting => ("disconnect", crate::trf!("Desconectar: {}", "Disconnect: {}", p.name)),
            _ => ("disconnect", crate::trf!("Cancelar: {}", "Cancel: {}", p.name)),
        };
        menu.append(&MenuItem::with_id(app, format!("{action}:{}", p.id), label, true, None::<&str>)?)?;
    }
    if profiles.is_empty() {
        menu.append(&MenuItem::with_id(app, "none", crate::i18n::tr("Nenhum perfil", "No profiles"), false, None::<&str>)?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "open", crate::i18n::tr("Abrir o Travessia", "Open Travessia"), true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "quit", crate::i18n::tr("Sair (desconecta)", "Quit (disconnects)"), true, None::<&str>)?)?;
    Ok(menu)
}

/// Atualiza ícone, dica e menu. Chamado a cada mudança de estado ou de perfis.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    let state = app.state::<AppState>();
    let names = connected_names(&state);
    if let Ok(icon) = Image::from_bytes(if names.is_empty() { ICON_OFF } else { ICON_ON }) {
        let _ = tray.set_icon(Some(icon));
    }
    let busy = state.vpn.statuses().into_iter().find(|s| !s.state.is_free() && s.state != State::Connected);
    let tip = match (names.is_empty(), busy) {
        (_, Some(s)) => format!("Travessia: {}", s.message),
        (false, _) => crate::trf!("Travessia: conectado ({})", "Travessia: connected ({})", names.join(", ")),
        _ => crate::i18n::tr("Travessia: desconectado", "Travessia: disconnected").into(),
    };
    let _ = tray.set_tooltip(Some(tip));
    if let Ok(menu) = build_menu(app) {
        let _ = tray.set_menu(Some(menu));
    }
}
