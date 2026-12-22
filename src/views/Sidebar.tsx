import { tr } from "../lib/i18n";
import { Icon } from "../components/Icon";
import { Logo } from "../components/Logo";
import { authIcon, tone } from "../lib/labels";
import { McpButton } from "../mcp/McpPanel";
import { useApp } from "../state/store";

export function Sidebar() {
  const profiles = useApp((s) => s.profiles);
  const selectedId = useApp((s) => s.selectedId);
  const statuses = useApp((s) => s.statuses);
  const select = useApp((s) => s.select);
  const edit = useApp((s) => s.edit);
  const openSettings = useApp((s) => s.openSettings);

  return (
    <nav className="sidebar" aria-label={tr("Perfis", "Profiles")}>
      <div className="brand">
        <Logo size={32} />
        <div>
          <div className="brand-name">Travessia</div>
          <div className="brand-sub">VPN</div>
        </div>
      </div>

      <div className="side-head">
        <span>{tr("Perfis", "Profiles")}</span>
        <button className="icon-btn" onClick={() => edit("new")} title={tr("Novo perfil", "New profile")} aria-label={tr("Novo perfil", "New profile")}>
          <Icon name="plus" size={16} />
        </button>
      </div>

      <ul className="profile-list">
        {profiles.map((p) => {
          const status = statuses[p.id];
          const t = status ? tone(status.state) : "off";
          return (
            <li key={p.id}>
              <button className={`profile-item ${p.id === selectedId ? "active" : ""}`} onClick={() => select(p.id)}>
                <span className={`profile-icon ${t}`}>
                  <Icon name={authIcon[p.auth]} size={15} />
                </span>
                <span className="profile-text">
                  <span className="profile-name">{p.name}</span>
                  <span className="profile-host">{p.host}</span>
                </span>
                {t !== "off" && <span className={`led ${t}`} title={status?.message} />}
              </button>
            </li>
          );
        })}
      </ul>
      {profiles.length === 0 && <p className="side-empty">{tr("Nenhum perfil ainda.", "No profiles yet.")}</p>}

      <EnvWarning />

      <McpButton className="side-link" />
      <button className="side-link" onClick={() => openSettings(true)}>
        <Icon name="settings" size={15} />{tr(" Preferências", " Preferences")}
      </button>
    </nav>
  );
}

function EnvWarning() {
  const env = useApp((s) => s.env);
  const isolated = useApp((s) => s.profiles.some((p) => p.isolated && p.direct_internet));
  if (!env) return null;
  const items: { title: string; fix: string }[] = [];
  if (!env.openfortivpn_version) items.push({ title: tr("openfortivpn não instalado", "openfortivpn not installed"), fix: "sudo apt install openfortivpn" });
  if (!env.pkexec_installed) items.push({ title: tr("pkexec não instalado", "pkexec not installed"), fix: "sudo apt install pkexec" });
  if (!env.helper_installed) items.push({ title: tr("Componente de conexão ausente", "Connection component missing"), fix: "sudo ./scripts/instalar-helper.sh" });
  else if (env.helper_outdated) items.push({ title: tr("Componente de conexão antigo", "Connection component outdated"), fix: "sudo ./scripts/instalar-helper.sh" });
  if (!env.slirp4netns_installed && isolated) items.push({ title: tr("Sem internet no espaço isolado", "No internet in the isolated space"), fix: "sudo apt install slirp4netns" });
  if (!items.length) return null;
  return (
    <div className="env-warning" role="alert">
      <div className="env-title">
        <Icon name="alert" size={14} />{tr(" Falta preparar o sistema", " The system needs some setup")}
      </div>
      {items.map((i) => (
        <div key={i.title} className="env-item">
          <span>{i.title}</span>
          <code>{i.fix}</code>
        </div>
      ))}
      {(!env.helper_installed || env.helper_outdated) && <p>{tr("Ou instale o pacote .deb, que traz tudo junto.", "Or install the .deb package, which includes everything.")}</p>}
    </div>
  );
}
