import { useEffect, useMemo, useState } from "react";
import { api, errorText } from "../api/commands";
import type { DesktopApp, Profile, SpaceTarget } from "../api/types";
import { Icon } from "../components/Icon";
import { Modal } from "../components/Modal";
import { tr } from "../lib/i18n";
import { useApp } from "../state/store";

/** Abrir programas no espaço isolado de uma VPN conectada, e ver quais já estão nele. */
export function SpacePanel({ profile }: { profile: Profile }) {
  const notify = useApp((s) => s.notify);
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [picking, setPicking] = useState(false);
  const [programs, setPrograms] = useState<string[]>([]);

  useEffect(() => {
    let alive = true;
    const load = () => api.spacePrograms(profile.id).then((p) => alive && setPrograms(p)).catch(() => {});
    load();
    const id = setInterval(load, 3000);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, [profile.id]);

  const open = async (target: SpaceTarget) => {
    setPicking(false);
    setBusy(true);
    try {
      await api.openInVpn(profile.id, target);
      setPrograms(await api.spacePrograms(profile.id));
    } catch (e) {
      notify(errorText(e), "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="space">
      <div className="space-head">
        <strong>{tr("Abrir nesta VPN", "Open in this VPN")}</strong>
        <span>{tr("Só o que você abrir aqui usa a VPN. O resto do computador continua igual.", "Only what you open here uses the VPN. The rest of the computer stays the same.")}</span>
      </div>
      <form
        className="space-actions"
        onSubmit={(e) => {
          e.preventDefault();
          open({ kind: "browser", url });
        }}
      >
        <input value={url} onChange={(e) => setUrl(e.target.value)} placeholder={tr("intranet.empresa.com (opcional)", "intranet.company.com (optional)")} aria-label={tr("Endereço para abrir", "Address to open")} spellCheck={false} />
        <button className="primary" type="submit" disabled={busy}>
          <Icon name="globe" size={15} /> {busy ? tr("Abrindo…", "Opening…") : tr("Navegador", "Browser")}
        </button>
        <button type="button" onClick={() => open({ kind: "terminal" })} disabled={busy}>
          <Icon name="terminal" size={15} /> Terminal
        </button>
        <button type="button" onClick={() => setPicking(true)} disabled={busy}>
          <Icon name="plus" size={15} />{tr(" Outro programa", " Another app")}
        </button>
      </form>
      {programs.length > 0 && (
        <div className="space-programs">
          {tr("Abertos aqui:", "Open here:")}
          {programs.map((p) => (
            <span key={p} className="chip">
              {p}
            </span>
          ))}
        </div>
      )}
      {picking && <AppPicker onPick={(id) => open({ kind: "app", id })} onClose={() => setPicking(false)} />}
    </section>
  );
}

function AppPicker({ onPick, onClose }: { onPick: (id: string) => void; onClose: () => void }) {
  const [apps, setApps] = useState<DesktopApp[] | null>(null);
  const [search, setSearch] = useState("");
  useEffect(() => {
    api.listApps().then(setApps).catch(() => setApps([]));
  }, []);
  const shown = useMemo(() => (apps ?? []).filter((a) => a.name.toLowerCase().includes(search.trim().toLowerCase())), [apps, search]);
  return (
    <Modal
      title={tr("Abrir um programa nesta VPN", "Open an app in this VPN")}
      subtitle={tr("Se ele já estiver aberto fora da VPN, feche-o antes.", "If it is already open outside the VPN, close it first.")}
      icon="shield"
      onClose={onClose}
      width={460}
      footer={
        <>
          <span className="spacer" />
          <button type="button" onClick={onClose}>
            {tr("Cancelar", "Cancel")}
          </button>
        </>
      }
    >
      <label className="field">
        <span>{tr("Procurar", "Search")}</span>
        <input autoFocus value={search} onChange={(e) => setSearch(e.target.value)} />
      </label>
      <ul className="app-list">
        {shown.map((a) => (
          <li key={a.id}>
            <button type="button" onClick={() => onPick(a.id)}>
              {a.name}
            </button>
          </li>
        ))}
      </ul>
      {apps && shown.length === 0 && <p className="side-empty">{tr("Nenhum programa encontrado.", "No apps found.")}</p>}
    </Modal>
  );
}
