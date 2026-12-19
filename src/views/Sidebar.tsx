import { Icon } from "../components/Icon";
import { Logo } from "../components/Logo";
import { authIcon, tone } from "../lib/labels";
import { useApp } from "../state/store";

export function Sidebar() {
  const profiles = useApp((s) => s.profiles);
  const selectedId = useApp((s) => s.selectedId);
  const status = useApp((s) => s.status);
  const select = useApp((s) => s.select);
  const edit = useApp((s) => s.edit);
  const openSettings = useApp((s) => s.openSettings);

  return (
    <nav className="sidebar" aria-label="Perfis">
      <div className="brand">
        <Logo size={32} />
        <div>
          <div className="brand-name">Travessia</div>
          <div className="brand-sub">VPN</div>
        </div>
      </div>

      <div className="side-head">
        <span>Perfis</span>
        <button className="icon-btn" onClick={() => edit("new")} title="Novo perfil" aria-label="Novo perfil">
          <Icon name="plus" size={16} />
        </button>
      </div>

      <ul className="profile-list">
        {profiles.map((p) => {
          const mine = status.profile_id === p.id;
          const t = mine ? tone(status.state) : "off";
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
                {t !== "off" && <span className={`led ${t}`} title={status.message} />}
              </button>
            </li>
          );
        })}
      </ul>
      {profiles.length === 0 && <p className="side-empty">Nenhum perfil ainda.</p>}

      <EnvWarning />

      <button className="side-link" onClick={() => openSettings(true)}>
        <Icon name="settings" size={15} /> Preferências
      </button>
    </nav>
  );
}

function EnvWarning() {
  const env = useApp((s) => s.env);
  if (!env) return null;
  const items: { title: string; fix: string }[] = [];
  if (!env.openfortivpn_version) items.push({ title: "openfortivpn não instalado", fix: "sudo apt install openfortivpn" });
  if (!env.pkexec_installed) items.push({ title: "pkexec não instalado", fix: "sudo apt install pkexec" });
  if (!env.helper_installed) items.push({ title: "Componente de conexão ausente", fix: "sudo ./scripts/instalar-helper.sh" });
  else if (env.helper_outdated) items.push({ title: "Componente de conexão antigo", fix: "sudo ./scripts/instalar-helper.sh" });
  if (!items.length) return null;
  return (
    <div className="env-warning" role="alert">
      <div className="env-title">
        <Icon name="alert" size={14} /> Falta preparar o sistema
      </div>
      {items.map((i) => (
        <div key={i.title} className="env-item">
          <span>{i.title}</span>
          <code>{i.fix}</code>
        </div>
      ))}
      {(!env.helper_installed || env.helper_outdated) && <p>Ou instale o pacote .deb, que traz tudo junto.</p>}
    </div>
  );
}
