import { tr } from "./lib/i18n";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { api, errorText } from "./api/commands";
import type { LogLine, Status } from "./api/types";
import { Icon } from "./components/Icon";
import { McpHost } from "./mcp/McpHost";
import { useApp, useSelected } from "./state/store";
import { ConnectionView } from "./views/ConnectionView";
import { EmptyState } from "./views/EmptyState";
import { ProfileEditor } from "./views/ProfileEditor";
import { SettingsDialog } from "./views/SettingsDialog";
import { Sidebar } from "./views/Sidebar";

// A carga inicial roda uma vez, mesmo com o StrictMode montando o componente duas vezes.
let started = false;

async function init() {
  const st = useApp.getState();
  try {
    (await api.statuses()).forEach(st.setStatus);
    await st.loadProfiles();
    await st.refreshSettings();
    const env = await api.environment();
    useApp.setState({ env });
    if (env.openfortivpn_version) st.log(tr(`openfortivpn ${env.openfortivpn_version} encontrado.`, `openfortivpn ${env.openfortivpn_version} found.`));
  } catch (e) {
    st.notify(errorText(e), "error");
  }
}

export default function App() {
  const selected = useSelected();
  const loaded = useApp((s) => s.profiles.length > 0);
  const toast = useApp((s) => s.toast);

  useEffect(() => {
    const unlisten = [
      listen<Status>("vpn-status", (e) => {
        const st = useApp.getState();
        const started = (st.statuses[e.payload.profile_id ?? ""]?.state ?? "idle") === "idle" && e.payload.state !== "idle";
        st.setStatus(e.payload);
        // Mostra o perfil que começou a conectar, sem tirar a pessoa de outro a cada mudança.
        if (e.payload.profile_id && started) st.select(e.payload.profile_id);
      }),
      listen<LogLine>("vpn-log", (e) => useApp.getState().log(e.payload.line, e.payload.level, e.payload.profile_id)),
      listen<string>("select-profile", (e) => useApp.getState().select(e.payload)),
    ];
    if (!started) {
      started = true;
      init();
    }
    return () => unlisten.forEach((p) => p.then((f) => f()));
  }, []);

  return (
    <div className="app">
      <Sidebar />
      <main className="main">{selected ? <ConnectionView profile={selected} /> : !loaded && <EmptyState />}</main>
      <ProfileEditor />
      <SettingsDialog />
      <McpHost />
      {toast && (
        <div className={`toast ${toast.tone}`} role="status">
          <Icon name={toast.tone === "error" ? "alert" : "check"} size={16} />
          {toast.text}
        </div>
      )}
    </div>
  );
}
