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
  { kind: "saml", hint: "Login único no navegador, com MFA" },
  { kind: "password", hint: "Usuário da VPN, com código opcional" },
  { kind: "certificate", hint: "Arquivos .crt/.pem e .key" },
];

function Editor({ profile }: { profile: Profile | null }) {
  const close = () => useApp.getState().edit(null);
  const { loadProfiles, select, notify, refreshSettings } = useApp.getState();
  const settings = useApp((s) => s.settings);
  const [p, setP] = useState<Profile>(profile ?? emptyProfile());
  const [gateway, setGateway] = useState(profile ? profile.host : "");
  const [certs, setCerts] = useState((profile?.trusted_certs ?? []).join("\n"));
  const [autoConnect, setAutoConnect] = useState(!!profile && settings?.auto_connect_id === profile.id);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const up = (patch: Partial<Profile>) => setP((cur) => ({ ...cur, ...patch }));

  const pick = async (field: "cert_path" | "key_path") => {
    const file = await open({ multiple: false, directory: false, title: field === "cert_path" ? "Certificado (PEM)" : "Chave privada (PEM)" });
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
      notify(profile ? "Perfil atualizado." : "Perfil criado.");
      close();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!profile) return;
    if (!window.confirm(`Apagar o perfil "${profile.name}"? A senha guardada também será apagada.`)) return;
    try {
      await api.deleteProfile(profile.id);
      await loadProfiles();
      await refreshSettings();
      notify("Perfil apagado.");
      close();
    } catch (err) {
      setError(errorText(err));
    }
  };

  return (
    <Modal
      title={profile ? "Editar perfil" : "Novo perfil"}
      subtitle="Os dados ficam só neste computador. Senhas vão para o cofre do sistema."
      icon="shield"
      onClose={close}
      width={600}
      footer={
        <>
          {profile && (
            <button type="button" className="danger-link" onClick={remove}>
              <Icon name="trash" size={14} /> Apagar
            </button>
          )}
          <span className="spacer" />
          <button type="button" onClick={close}>
            Cancelar
          </button>
          <button className="primary" type="submit" form="profile-form" disabled={busy}>
            {busy ? "Salvando…" : "Salvar"}
          </button>
        </>
      }
    >
      <form id="profile-form" className="editor" onSubmit={save} autoComplete="off">
        <div className="grid">
          <label className="field span-2">
            <span>Nome</span>
            <input value={p.name} onChange={(e) => up({ name: e.target.value })} placeholder="VPN da empresa" required />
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
              placeholder="vpn.empresa.com.br"
              spellCheck={false}
              required
            />
          </label>
          <label className="field">
            <span>Porta</span>
            <input type="number" min={1} max={65535} value={p.port} onChange={(e) => up({ port: Number(e.target.value) })} required />
          </label>
          <label className="field">
            <span>Realm (opcional)</span>
            <input value={p.realm} onChange={(e) => up({ realm: e.target.value })} spellCheck={false} />
          </label>
        </div>

        <div className="section-title">Como entrar</div>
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
              <span>Usuário{p.auth === "certificate" ? " (se o gateway pedir)" : ""}</span>
              <input value={p.username} onChange={(e) => up({ username: e.target.value })} placeholder="maria.silva" spellCheck={false} />
            </label>
          </div>
        )}
        {p.auth === "certificate" && (
          <div className="grid">
            <FilePick label="Certificado" value={p.cert_path} onPick={() => pick("cert_path")} onChange={(v) => up({ cert_path: v })} />
            <FilePick label="Chave privada" value={p.key_path} onPick={() => pick("key_path")} onChange={(v) => up({ key_path: v })} />
          </div>
        )}
        {p.auth === "saml" && (
          <div className="segmented">
            <button type="button" className={p.login_mode === "system" ? "on" : ""} onClick={() => up({ login_mode: "system" })}>
              Navegador do sistema
            </button>
            <button type="button" className={p.login_mode === "embedded" ? "on" : ""} onClick={() => up({ login_mode: "embedded" })}>
              Janela do app
            </button>
          </div>
        )}

        <div className="section-title">Opções</div>
        <div className="toggles">
          {p.auth !== "saml" && (
            <Toggle
              checked={p.ask_otp}
              onChange={(v) => up({ ask_otp: v })}
              label="Pedir código de verificação"
              hint="FortiToken, e-mail ou SMS. O app pergunta o código a cada conexão."
            />
          )}
          <Toggle
            checked={p.always_up}
            onChange={(v) => up({ always_up: v })}
            label="Sempre conectado"
            hint={p.ask_otp ? "Não funciona com código de verificação: cada reconexão pediria um código novo." : "Se a conexão cair, reconecta sozinho a cada 10 segundos."}
            disabled={p.ask_otp}
          />
          <Toggle
            checked={autoConnect}
            onChange={setAutoConnect}
            label="Conectar ao abrir o app"
            hint={p.auth === "saml" ? "Abre o login no navegador logo que o app inicia." : "Usa a senha guardada no cofre."}
          />
        </div>

        <details className="advanced">
          <summary>
            <Icon name="chevron" size={12} /> Avançado
          </summary>
          <div className="toggles">
            <Toggle checked={p.set_dns} onChange={(v) => up({ set_dns: v })} label="Usar o DNS da VPN" hint="Nomes internos da empresa passam a resolver." />
            <Toggle checked={p.set_routes} onChange={(v) => up({ set_routes: v })} label="Aplicar as rotas da VPN" />
            <Toggle
              checked={p.half_internet_routes}
              onChange={(v) => up({ half_internet_routes: v })}
              label="Mandar toda a internet pela VPN"
              hint="Usa rotas 0.0.0.0/1 e 128.0.0.0/1, sem apagar a rota padrão."
            />
          </div>
          <div className="grid">
            {p.auth === "saml" && (
              <label className="field">
                <span>Porta de retorno do SAML</span>
                <input type="number" min={1024} max={65535} value={p.saml_port} onChange={(e) => up({ saml_port: Number(e.target.value) })} />
              </label>
            )}
            <label className="field span-4">
              <span>Certificados confiáveis do gateway (SHA-256, um por linha)</span>
              <textarea rows={2} value={certs} onChange={(e) => setCerts(e.target.value)} spellCheck={false} placeholder="Só se o gateway usa certificado próprio" />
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
        <button type="button" onClick={onPick} aria-label={`Escolher ${label.toLowerCase()}`}>
          <Icon name="file" size={14} />
        </button>
      </div>
    </label>
  );
}
