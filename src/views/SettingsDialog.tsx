import { tr } from "../lib/i18n";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, errorText } from "../api/commands";
import type { AppSettings } from "../api/types";
import { Icon } from "../components/Icon";
import { Modal } from "../components/Modal";
import { Toggle } from "../components/Toggle";
import { useApp } from "../state/store";

export function SettingsDialog() {
  const isOpen = useApp((s) => s.settingsOpen);
  const current = useApp((s) => s.settings);
  if (!isOpen || !current) return null;
  return <Dialog initial={current} />;
}

function Dialog({ initial }: { initial: AppSettings }) {
  const { openSettings, refreshSettings, notify, loadProfiles } = useApp.getState();
  const profiles = useApp((s) => s.profiles);
  const env = useApp((s) => s.env);
  const [s, setS] = useState(initial);
  const [version, setVersion] = useState("");
  const close = () => openSettings(false);
  const up = (patch: Partial<AppSettings>) => setS((cur) => ({ ...cur, ...patch }));

  useEffect(() => {
    api.version().then(setVersion).catch(() => {});
  }, []);

  const apply = async () => {
    try {
      const { launch_at_login, ...rest } = s;
      await api.saveSettings(rest, launch_at_login);
      await refreshSettings();
      notify(tr("Preferências salvas.", "Preferences saved."));
      close();
    } catch (e) {
      notify(errorText(e), "error");
    }
  };

  const exportProfiles = async () => {
    const path = await save({ defaultPath: "travessia-perfis.json", title: tr("Exportar perfis", "Export profiles") });
    if (!path) return;
    try {
      const n = await api.exportProfiles(path);
      notify(tr(`${n} ${n === 1 ? "perfil exportado" : "perfis exportados"} (sem as senhas).`, `${n} ${n === 1 ? "profile exported" : "profiles exported"} (without passwords).`));
    } catch (e) {
      notify(errorText(e), "error");
    }
  };

  const importProfiles = async () => {
    const path = await open({ multiple: false, directory: false, title: tr("Importar perfis", "Import profiles"), filters: [{ name: tr("Perfis", "Profiles"), extensions: ["json"] }] });
    if (typeof path !== "string") return;
    try {
      const n = await api.importProfiles(path);
      await loadProfiles();
      notify(n ? `${n} ${n === 1 ? tr("perfil importado", "profile imported") : tr("perfis importados", "profiles imported")}.` : tr("Nenhum perfil novo no arquivo.", "No new profiles in the file."));
    } catch (e) {
      notify(errorText(e), "error");
    }
  };

  return (
    <Modal
      title={tr("Preferências", "Preferences")}
      icon="settings"
      onClose={close}
      width={540}
      footer={
        <>
          <span className="spacer" />
          <button onClick={close}>{tr("Cancelar", "Cancel")}</button>
          <button className="primary" onClick={apply}>
            {tr("Salvar", "Save")}
          </button>
        </>
      }
    >
      <div className="section-title first">{tr("Ao iniciar", "On startup")}</div>
      <div className="toggles">
        <Toggle checked={s.launch_at_login} onChange={(v) => up({ launch_at_login: v })} label={tr("Iniciar com o sistema", "Start with the system")} hint={tr("Abre na bandeja quando você entra no computador.", "Opens in the tray when you log in to the computer.")} />
        <Toggle checked={s.start_minimized} onChange={(v) => up({ start_minimized: v })} label={tr("Abrir minimizado na bandeja", "Open minimized to the tray")} />
        <label className="toggle-row">
          <span className="toggle-text">
            <span className="toggle-label">{tr("Conectar automaticamente", "Connect automatically")}</span>
            <span className="toggle-hint">{tr("Perfis com senha usam a senha guardada no cofre.", "Profiles with a password use the one saved in the vault.")}</span>
          </span>
          <select value={s.auto_connect_id ?? ""} onChange={(e) => up({ auto_connect_id: e.target.value || null })}>
            <option value="">{tr("Nenhum perfil", "No profile")}</option>
            {profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
      </div>

      <div className="section-title">{tr("Janela e avisos", "Window and notifications")}</div>
      <div className="toggles">
        <Toggle checked={s.close_to_tray} onChange={(v) => up({ close_to_tray: v })} label={tr("Fechar para a bandeja", "Close to the tray")} hint={tr("A VPN continua ligada com a janela fechada. Para sair, use o menu da bandeja.", "The VPN stays on with the window closed. To quit, use the tray menu.")} />
        <Toggle checked={s.notifications} onChange={(v) => up({ notifications: v })} label={tr("Notificações", "Notifications")} hint={tr("Avisa quando conecta, cai ou reconecta.", "Notifies you when it connects, drops or reconnects.")} />
      </div>

      <div className="section-title">{tr("Perfis", "Profiles")}</div>
      <div className="button-row">
        <button onClick={exportProfiles}>
          <Icon name="upload" size={14} />{tr(" Exportar", " Export")}
        </button>
        <button onClick={importProfiles}>
          <Icon name="download" size={14} />{tr(" Importar", " Import")}
        </button>
        <span className="muted small">{tr("As senhas não vão junto.", "Passwords are not included.")}</span>
      </div>

      <div className="about">
        <span>Travessia {version}</span>
        {env?.openfortivpn_version && <span>openfortivpn {env.openfortivpn_version}</span>}
        {env?.helper_protocol && <span>{tr("componente de conexão v", "connection component v")}{env.helper_protocol}</span>}
      </div>
    </Modal>
  );
}
