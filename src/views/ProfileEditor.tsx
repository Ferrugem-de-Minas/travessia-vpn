import { tr } from "../lib/i18n";
import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { api, errorText } from "../api/commands";
import { emptyProfile, type AuthKind, type Profile } from "../api/types";
import { Icon } from "../components/Icon";
import { Modal } from "../components/Modal";
import { Toggle } from "../components/Toggle";
import { splitGateway } from "../lib/format";
import { authIcon, authLabel } from "../lib/labels";
import { useApp } from "../state/store";

export function ProfileEditor() {
  const editing = useApp((s) => s.editing);
  if (!editing) return null;
  const profile = editing === "new" ? null : editing;
  return <Editor key={profile?.id ?? "new"} profile={profile} />;
}

const AUTHS: { kind: AuthKind; hint: string }[] = [
  { kind: "saml", hint: tr("Login único no navegador, com MFA", "Single sign-on in the browser, with MFA") },
  { kind: "password", hint: tr("Usuário da VPN, com código opcional", "VPN username, with an optional code") },
  { kind: "certificate", hint: tr("Arquivos .crt/.pem e .key", ".crt/.pem and .key files") },
];

function Editor({ profile }: { profile: Profile | null }) {
  const close = () => useApp.getState().edit(null);
  const { loadProfiles, select, notify, refreshSettings } = useApp.getState();
  const settings = useApp((s) => s.settings);
  const [p, setP] = useState<Profile>(profile ?? emptyProfile());
  const [gateway, setGateway] = useState(profile ? profile.host : "");
  const [certs, setCerts] = useState((profile?.trusted_certs ?? []).join("\n"));
  const [domains, setDomains] = useState((profile?.dns_domains ?? []).join("\n"));
  const [autoConnect, setAutoConnect] = useState(!!profile && settings?.auto_connect_id === profile.id);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const up = (patch: Partial<Profile>) => setP((cur) => ({ ...cur, ...patch }));

  const pick = async (field: "cert_path" | "key_path") => {
    const file = await open({ multiple: false, directory: false, title: field === "cert_path" ? tr("Certificado (PEM)", "Certificate (PEM)") : tr("Chave privada (PEM)", "Private key (PEM)") });
    if (typeof file === "string") up({ [field]: file });
  };

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    const { host, port } = splitGateway(gateway);
    const draft: Profile = {
      ...p,
      host,
      port: port ?? p.port,
      trusted_certs: certs.split(/\s+/).filter(Boolean),
      dns_domains: domains.split(/[\s,;]+/).filter(Boolean),
    };
    setBusy(true);
    try {
      const saved = await api.saveProfile(draft);
      if (settings) {
        const isAuto = settings.auto_connect_id === saved.id;
        if (autoConnect !== isAuto) {
          const { launch_at_login, ...rest } = settings;
          await api.saveSettings({ ...rest, auto_connect_id: autoConnect ? saved.id : null }, launch_at_login);
          await refreshSettings();
        }
      }
      await loadProfiles();
      select(saved.id);
      notify(profile ? tr("Perfil atualizado.", "Profile updated.") : tr("Perfil criado.", "Profile created."));
      close();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!profile) return;
    if (!window.confirm(tr(`Apagar o perfil "${profile.name}"? A senha guardada também será apagada.`, `Delete the profile "${profile.name}"? The saved password will also be deleted.`))) return;
    try {
      await api.deleteProfile(profile.id);
      await loadProfiles();
      await refreshSettings();
      notify(tr("Perfil apagado.", "Profile deleted."));
      close();
    } catch (err) {
      setError(errorText(err));
    }
  };

  return (
    <Modal
      title={profile ? tr("Editar perfil", "Edit profile") : tr("Novo perfil", "New profile")}
      subtitle={tr("Os dados ficam só neste computador. Senhas vão para o cofre do sistema.", "Your data stays on this computer. Passwords go to the system vault.")}
      icon="shield"
      onClose={close}
      width={600}
      footer={
        <>
          {profile && (
            <button type="button" className="danger-link" onClick={remove}>
              <Icon name="trash" size={14} />{tr(" Apagar", " Delete")}
            </button>
          )}
          <span className="spacer" />
          <button type="button" onClick={close}>
            {tr("Cancelar", "Cancel")}
          </button>
          <button className="primary" type="submit" form="profile-form" disabled={busy}>
            {busy ? tr("Salvando…", "Saving…") : tr("Salvar", "Save")}
          </button>
        </>
      }
    >
      <form id="profile-form" className="editor" onSubmit={save} autoComplete="off">
        <div className="grid">
          <label className="field span-2">
            <span>{tr("Nome", "Name")}</span>
            <input value={p.name} onChange={(e) => up({ name: e.target.value })} placeholder={tr("VPN da empresa", "Company VPN")} required />
          </label>
          <label className="field span-2">
            <span>Gateway</span>
            <input
              value={gateway}
              onChange={(e) => setGateway(e.target.value)}
              onBlur={() => {
                const { port } = splitGateway(gateway);
                if (port) up({ port });
              }}
              placeholder={tr("vpn.empresa.com.br", "vpn.company.com")}
              spellCheck={false}
              required
            />
          </label>
          <label className="field">
            <span>{tr("Porta", "Port")}</span>
            <input type="number" min={1} max={65535} value={p.port} onChange={(e) => up({ port: Number(e.target.value) })} required />
          </label>
          <label className="field">
            <span>{tr("Realm (opcional)", "Realm (optional)")}</span>
            <input value={p.realm} onChange={(e) => up({ realm: e.target.value })} spellCheck={false} />
          </label>
        </div>

        <div className="section-title">{tr("Como entrar", "How to log in")}</div>
        <div className="auth-cards" role="radiogroup">
          {AUTHS.map((a) => (
            <button
              type="button"
              key={a.kind}
              role="radio"
              aria-checked={p.auth === a.kind}
              className={`auth-card ${p.auth === a.kind ? "on" : ""}`}
              onClick={() => up({ auth: a.kind })}
            >
              <Icon name={authIcon[a.kind]} size={18} />
              <strong>{authLabel[a.kind]}</strong>
              <span>{a.hint}</span>
            </button>
          ))}
        </div>

        {p.auth !== "saml" && (
          <div className="grid">
            <label className="field span-2">
              <span>{tr("Usuário", "Username")}{p.auth === "certificate" ? tr(" (se o gateway pedir)", " (if the gateway asks)") : ""}</span>
              <input value={p.username} onChange={(e) => up({ username: e.target.value })} placeholder={tr("maria.silva", "mary.smith")} spellCheck={false} />
            </label>
          </div>
        )}
        {p.auth === "certificate" && (
          <div className="grid">
            <FilePick label={tr("Certificado", "Certificate")} value={p.cert_path} onPick={() => pick("cert_path")} onChange={(v) => up({ cert_path: v })} />
            <FilePick label={tr("Chave privada", "Private key")} value={p.key_path} onPick={() => pick("key_path")} onChange={(v) => up({ key_path: v })} />
          </div>
        )}
        {p.auth === "saml" && (
          <div className="segmented">
            <button type="button" className={p.login_mode === "system" ? "on" : ""} onClick={() => up({ login_mode: "system" })}>
              {tr("Navegador do sistema", "System browser")}
            </button>
            <button type="button" className={p.login_mode === "embedded" ? "on" : ""} onClick={() => up({ login_mode: "embedded" })}>
              {tr("Janela do app", "App window")}
            </button>
          </div>
        )}

        <div className="section-title">{tr("Onde a VPN vale", "Where the VPN applies")}</div>
        <div className="segmented">
          <button type="button" aria-pressed={!p.isolated} className={p.isolated ? "" : "on"} onClick={() => up({ isolated: false })}>
            {tr("Computador inteiro", "Whole computer")}
          </button>
          <button type="button" aria-pressed={p.isolated} className={p.isolated ? "on" : ""} onClick={() => up({ isolated: true })}>
            {tr("Só nos programas que eu escolher", "Only in the apps I choose")}
          </button>
        </div>
        <p className="section-hint">
          {p.isolated
            ? tr("Espaço isolado: dá para ligar várias VPNs ao mesmo tempo, até com a mesma faixa de IP. Se a VPN cair, esses programas não vazam os acessos da empresa para fora.", "Isolated space: you can turn on several VPNs at once, even with the same IP range. If the VPN drops, these apps don't leak company access outside.")
            : tr("Como nos outros clientes: todos os programas passam a enxergar a rede da empresa.", "As in other clients: every app can see the company network.")}
        </p>
        {p.isolated && (
          <div className="toggles">
            <Toggle
              checked={p.direct_internet}
              onChange={(v) => up({ direct_internet: v })}
              label={tr("Internet normal no espaço isolado", "Normal internet in the isolated space")}
              hint={tr("Sites de fora abrem pela sua conexão. Se a empresa manda tudo pela VPN, isso é respeitado.", "Outside sites open through your connection. If the company sends everything through the VPN, that is respected.")}
            />
          </div>
        )}

        <div className="section-title">{tr("Opções", "Options")}</div>
        <div className="toggles">
          {p.auth !== "saml" && (
            <Toggle
              checked={p.ask_otp}
              onChange={(v) => up({ ask_otp: v })}
              label={tr("Pedir código de verificação", "Ask for a verification code")}
              hint={tr("FortiToken, e-mail ou SMS. O app pergunta o código a cada conexão.", "FortiToken, email or SMS. The app asks for the code on each connection.")}
            />
          )}
          <Toggle
            checked={p.always_up}
            onChange={(v) => up({ always_up: v })}
            label={tr("Sempre conectado", "Always connected")}
            hint={p.ask_otp ? tr("Não funciona com código de verificação: cada reconexão pediria um código novo.", "Doesn't work with a verification code: each reconnection would need a new code.") : tr("Se a conexão cair, reconecta sozinho a cada 10 segundos.", "If the connection drops, reconnects automatically every 10 seconds.")}
            disabled={p.ask_otp}
          />
          <Toggle
            checked={autoConnect}
            onChange={setAutoConnect}
            label={tr("Conectar ao abrir o app", "Connect when the app opens")}
            hint={p.auth === "saml" ? tr("Abre o login no navegador logo que o app inicia.", "Opens the login in the browser as soon as the app starts.") : tr("Usa a senha guardada no cofre.", "Uses the password saved in the vault.")}
          />
        </div>

        <details className="advanced">
          <summary>
            <Icon name="chevron" size={12} />{tr(" Avançado", " Advanced")}
          </summary>
          <div className="toggles">
            <Toggle checked={p.set_dns} onChange={(v) => up({ set_dns: v })} label={tr("Usar o DNS da VPN", "Use the VPN's DNS")} hint={tr("Nomes internos da empresa passam a resolver.", "The company's internal names will resolve.")} />
            <Toggle checked={p.set_routes} onChange={(v) => up({ set_routes: v })} label={tr("Aplicar as rotas da VPN", "Apply the VPN routes")} />
            {!p.isolated && (
              <Toggle
                checked={p.split_dns}
                onChange={(v) => up({ split_dns: v })}
                label={tr("DNS dividido", "Split DNS")}
                hint={tr("Só os domínios da empresa perguntam ao DNS da VPN; o resto usa o seu.", "Only the company's domains ask the VPN's DNS; the rest uses yours.")}
                disabled={!p.set_dns}
              />
            )}
            <Toggle
              checked={p.half_internet_routes}
              onChange={(v) => up({ half_internet_routes: v })}
              label={tr("Mandar toda a internet pela VPN", "Send all internet traffic through the VPN")}
              hint={tr("Usa rotas 0.0.0.0/1 e 128.0.0.0/1, sem apagar a rota padrão.", "Uses the routes 0.0.0.0/1 and 128.0.0.0/1, without removing the default route.")}
            />
          </div>
          <div className="grid">
            {p.auth === "saml" && (
              <label className="field">
                <span>{tr("Porta de retorno do SAML", "SAML callback port")}</span>
                <input type="number" min={1024} max={65535} value={p.saml_port} onChange={(e) => up({ saml_port: Number(e.target.value) })} />
              </label>
            )}
            <label className="field">
              <span>{tr("Avisar o fim da sessão (horas)", "Session end notice (hours)")}</span>
              <input type="number" min={0} max={168} value={p.session_hours} onChange={(e) => up({ session_hours: Number(e.target.value) })} title={tr("Quantas horas o gateway deixa a sessão aberta. O aviso vem 10 minutos antes. 0 desliga.", "How many hours the gateway keeps the session open. The notice comes 10 minutes earlier. 0 turns it off.")} />
            </label>
            <label className="field span-4">
              <span>{tr("Domínios da empresa (além dos que o gateway informa)", "Company domains (besides the ones the gateway provides)")}</span>
              <textarea rows={2} value={domains} onChange={(e) => setDomains(e.target.value)} spellCheck={false} placeholder="corp.example.com" />
            </label>
            <label className="field span-4">
              <span>{tr("Certificados confiáveis do gateway (SHA-256, um por linha)", "Trusted gateway certificates (SHA-256, one per line)")}</span>
              <textarea rows={2} value={certs} onChange={(e) => setCerts(e.target.value)} spellCheck={false} placeholder={tr("Só se o gateway usa certificado próprio", "Only if the gateway uses its own certificate")} />
            </label>
          </div>
        </details>

        {error && (
          <p className="form-error">
            <Icon name="alert" size={14} /> {error}
          </p>
        )}
      </form>
    </Modal>
  );
}

function FilePick({ label, value, onPick, onChange }: { label: string; value: string; onPick: () => void; onChange: (v: string) => void }) {
  return (
    <label className="field span-2">
      <span>{label}</span>
      <div className="input-row">
        <input value={value} onChange={(e) => onChange(e.target.value)} placeholder="/home/…/vpn.pem" spellCheck={false} />
        <button type="button" onClick={onPick} aria-label={tr(`Escolher ${label.toLowerCase()}`, `Choose ${label.toLowerCase()}`)}>
          <Icon name="file" size={14} />
        </button>
      </div>
    </label>
  );
}
