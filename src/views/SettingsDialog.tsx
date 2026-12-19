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
      notify("Preferências salvas.");
      close();
    } catch (e) {
      notify(errorText(e), "error");
    }
  };

  const exportProfiles = async () => {
    const path = await save({ defaultPath: "travessia-perfis.json", title: "Exportar perfis" });
    if (!path) return;
    try {
      const n = await api.exportProfiles(path);
      notify(`${n} ${n === 1 ? "perfil exportado" : "perfis exportados"} (sem as senhas).`);
    } catch (e) {
      notify(errorText(e), "error");
    }
  };

  const importProfiles = async () => {
    const path = await open({ multiple: false, directory: false, title: "Importar perfis", filters: [{ name: "Perfis", extensions: ["json"] }] });
    if (typeof path !== "string") return;
    try {
      const n = await api.importProfiles(path);
      await loadProfiles();
      notify(n ? `${n} ${n === 1 ? "perfil importado" : "perfis importados"}.` : "Nenhum perfil novo no arquivo.");
    } catch (e) {
      notify(errorText(e), "error");
    }
  };

  return (
    <Modal
      title="Preferências"
      icon="settings"
      onClose={close}
      width={540}
      footer={
        <>
          <span className="spacer" />
          <button onClick={close}>Cancelar</button>
          <button className="primary" onClick={apply}>
            Salvar
          </button>
        </>
      }
    >
      <div className="section-title first">Ao iniciar</div>
      <div className="toggles">
        <Toggle checked={s.launch_at_login} onChange={(v) => up({ launch_at_login: v })} label="Iniciar com o sistema" hint="Abre na bandeja quando você entra no computador." />
        <Toggle checked={s.start_minimized} onChange={(v) => up({ start_minimized: v })} label="Abrir minimizado na bandeja" />
        <label className="toggle-row">
          <span className="toggle-text">
            <span className="toggle-label">Conectar automaticamente</span>
            <span className="toggle-hint">Perfis com senha usam a senha guardada no cofre.</span>
          </span>
          <select value={s.auto_connect_id ?? ""} onChange={(e) => up({ auto_connect_id: e.target.value || null })}>
            <option value="">Nenhum perfil</option>
            {profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
      </div>

      <div className="section-title">Janela e avisos</div>
      <div className="toggles">
        <Toggle checked={s.close_to_tray} onChange={(v) => up({ close_to_tray: v })} label="Fechar para a bandeja" hint="A VPN continua ligada com a janela fechada. Para sair, use o menu da bandeja." />
        <Toggle checked={s.notifications} onChange={(v) => up({ notifications: v })} label="Notificações" hint="Avisa quando conecta, cai ou reconecta." />
      </div>

      <div className="section-title">Perfis</div>
      <div className="button-row">
        <button onClick={exportProfiles}>
          <Icon name="upload" size={14} /> Exportar
        </button>
        <button onClick={importProfiles}>
          <Icon name="download" size={14} /> Importar
        </button>
        <span className="muted small">As senhas não vão junto.</span>
      </div>

      <div className="about">
        <span>Travessia {version}</span>
        {env?.openfortivpn_version && <span>openfortivpn {env.openfortivpn_version}</span>}
        {env?.helper_protocol && <span>componente de conexão v{env.helper_protocol}</span>}
      </div>
    </Modal>
  );
}
