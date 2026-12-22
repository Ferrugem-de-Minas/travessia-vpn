import { tr } from "../lib/i18n";
import { useEffect, useRef, useState } from "react";
import { api, errorText } from "../api/commands";
import type { Profile, Traffic } from "../api/types";
import { Icon } from "../components/Icon";
import { formatBytes, formatDuration, formatRate } from "../lib/format";
import { authIcon, authLabel, stateLabel, tone } from "../lib/labels";
import { useApp, useStatus } from "../state/store";
import { DiagnosePanel } from "./DiagnosePanel";
import { LogPanel } from "./LogPanel";
import { SpacePanel } from "./SpacePanel";

export function ConnectionView({ profile }: { profile: Profile }) {
  const status = useStatus(profile.id);
  const statuses = useApp((s) => s.statuses);
  const profiles = useApp((s) => s.profiles);
  const edit = useApp((s) => s.edit);
  const autoId = useApp((s) => s.settings?.auto_connect_id);
  const state = status.state;
  const free = state === "idle" || state === "error";
  // Só uma VPN pode valer para o computador inteiro; as isoladas convivem com qualquer outra.
  const blocker = free && !profile.isolated ? profiles.find((p) => p.id !== profile.id && statuses[p.id] && !statuses[p.id].isolated && !["idle", "error"].includes(statuses[p.id].state)) : undefined;

  return (
    <div className="connection">
      <header className="conn-head">
        <div className="conn-title">
          <h1>{profile.name}</h1>
          <div className="conn-meta">
            <span className="mono">
              {profile.host}:{profile.port}
            </span>
            {profile.realm && <span className="chip">realm {profile.realm}</span>}
            <span className="chip">
              <Icon name={authIcon[profile.auth]} size={12} /> {authLabel[profile.auth]}
            </span>
            {profile.always_up && (
              <span className="chip accent" title={tr("Reconecta sozinho se cair", "Reconnects automatically if it drops")}>
                <Icon name="infinity" size={12} />{tr(" Sempre conectado", " Always connected")}
              </span>
            )}
            {profile.isolated && (
              <span className="chip accent" title={tr("Só os programas abertos aqui usam a VPN", "Only the apps opened here use the VPN")}>
                <Icon name="lock" size={12} />{tr(" Espaço isolado", " Isolated space")}
              </span>
            )}
            {autoId === profile.id && <span className="chip">{tr("Conecta ao abrir", "Connects on open")}</span>}
          </div>
        </div>
        <button className="ghost" onClick={() => edit(profile)} disabled={!free}>
          <Icon name="edit" size={14} />{tr(" Editar", " Edit")}
        </button>
      </header>

      <Hero profile={profile} state={state} blocker={blocker?.name} />

      {state === "error" && status.untrusted_digest && <CertTrust profile={profile} digest={status.untrusted_digest} />}
      {state === "connected" && status.isolated && <SpacePanel key={`s${profile.id}`} profile={profile} />}
      {(state === "connected" || state === "reconnecting") && <Details key={profile.id} id={profile.id} />}
      {state === "connected" && <DiagnosePanel key={`d${profile.id}`} profile={profile} />}

      <LogPanel profileId={profile.id} />
    </div>
  );
}

function Hero({ profile, state, blocker }: { profile: Profile; state: string; blocker?: string }) {
  const status = useStatus(profile.id);
  const otherBusy = !!blocker;
  const notify = useApp((s) => s.notify);
  const log = useApp((s) => s.log);
  const t = tone(state as never);
  const free = state === "idle" || state === "error";
  const needsInput = free && (profile.auth !== "saml" || profile.ask_otp);
  const [creds, setCreds] = useState({ password: "", otp: "", passphrase: "", remember: true });
  const [saved, setSaved] = useState({ password: false, passphrase: false });
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setCreds({ password: "", otp: "", passphrase: "", remember: true });
    api.savedSecrets(profile.id).then(setSaved).catch(() => {});
  }, [profile.id]);

  const message = otherBusy ? tr(`"${blocker}" já vale para o computador inteiro. Desconecte-a, ou ative o espaço isolado neste perfil para usar as duas.`, `"${blocker}" already covers the whole computer. Disconnect it, or turn on the isolated space in this profile to use both.`) : status.message !== stateLabel[status.state] ? status.message : "";

  const go = async () => {
    setBusy(true);
    try {
      if (free) {
        log(tr(`Conectando em ${profile.host}:${profile.port}...`, `Connecting to ${profile.host}:${profile.port}...`), "info", profile.id);
        await api.connect(profile.id, creds);
        setCreds((c) => ({ ...c, password: "", otp: "", passphrase: "" }));
        if (creds.remember && (creds.password || creds.passphrase)) setSaved(await api.savedSecrets(profile.id));
      } else {
        await api.disconnect(profile.id);
      }
    } catch (e) {
      notify(errorText(e), "error");
      log(errorText(e), "error", profile.id);
    } finally {
      setBusy(false);
    }
  };

  const label = free ? tr("Conectar", "Connect") : state === "connected" ? tr("Desconectar", "Disconnect") : state === "disconnecting" ? tr("Desconectando…", "Disconnecting…") : tr("Cancelar", "Cancel");

  return (
    <section className={`hero ${t}`}>
      <div className="hero-main">
        <div className={`orb ${t}`} aria-hidden="true">
          <span className="orb-ring" />
          <Icon name={t === "on" ? "shieldCheck" : t === "err" ? "alert" : "shield"} size={30} />
        </div>
        <div className="hero-text">
          <div className="hero-state">{otherBusy ? tr("Indisponível", "Unavailable") : stateLabel[state as keyof typeof stateLabel]}</div>
          {message && <div className="hero-msg">{message}</div>}
          {state === "connected" && status.ip && (
            <div className="hero-ip">
              {tr("IP na VPN ", "VPN IP ")}<span className="mono">{status.ip}</span>
            </div>
          )}
        </div>
        <button className={`connect-btn ${free ? "" : "stop"}`} onClick={go} disabled={busy || otherBusy || state === "disconnecting"}>
          <Icon name="power" size={18} /> {label}
        </button>
      </div>

      {needsInput && !otherBusy && (
        <form
          className="creds"
          onSubmit={(e) => {
            e.preventDefault();
            go();
          }}
        >
          {profile.auth !== "saml" && profile.username && (
            <label className="field">
              <span>{tr("Usuário", "Username")}</span>
              <input value={profile.username} readOnly className="readonly" tabIndex={-1} />
            </label>
          )}
          {profile.auth === "password" && (
            <label className="field">
              <span>{tr("Senha", "Password")}</span>
              <input
                type="password"
                autoComplete="off"
                value={creds.password}
                placeholder={saved.password ? tr("Guardada no cofre", "Saved in the vault") : tr("Senha da VPN", "VPN password")}
                onChange={(e) => setCreds({ ...creds, password: e.target.value })}
              />
            </label>
          )}
          {profile.auth === "certificate" && (
            <label className="field">
              <span>{tr("Passphrase da chave", "Key passphrase")}</span>
              <input
                type="password"
                autoComplete="off"
                value={creds.passphrase}
                placeholder={saved.passphrase ? tr("Guardada no cofre", "Saved in the vault") : tr("Se a chave tiver", "If the key has one")}
                onChange={(e) => setCreds({ ...creds, passphrase: e.target.value })}
              />
            </label>
          )}
          {profile.ask_otp && (
            <label className="field otp">
              <span>{tr("Código de verificação", "Verification code")}</span>
              <input
                inputMode="numeric"
                autoComplete="one-time-code"
                value={creds.otp}
                placeholder="000000"
                maxLength={12}
                onChange={(e) => setCreds({ ...creds, otp: e.target.value.trim() })}
              />
            </label>
          )}
          {profile.auth !== "saml" && (
            <label className="check">
              <input type="checkbox" checked={creds.remember} onChange={(e) => setCreds({ ...creds, remember: e.target.checked })} />
              {tr("Guardar no cofre do sistema", "Save in the system vault")}
            </label>
          )}
          <button type="submit" hidden />
        </form>
      )}
    </section>
  );
}

function CertTrust({ profile, digest }: { profile: Profile; digest: string }) {
  const notify = useApp((s) => s.notify);
  const loadProfiles = useApp((s) => s.loadProfiles);
  const trust = async () => {
    try {
      await api.trustCertificate(profile.id, digest);
      await loadProfiles();
      notify(tr("Certificado marcado como confiável neste perfil.", "Certificate marked as trusted for this profile."));
      await api.connect(profile.id);
    } catch (e) {
      notify(errorText(e), "error");
    }
  };
  return (
    <section className="cert-card">
      <span className="cert-icon">
        <Icon name="lock" size={18} />
      </span>
      <div className="cert-text">
        <strong>{tr("Certificado do gateway não reconhecido", "Gateway certificate not recognized")}</strong>
        <p>{tr("Confira com a TI se esta impressão digital (SHA-256) é a do gateway da empresa antes de confiar.", "Before trusting it, check with your IT team that this fingerprint (SHA-256) belongs to the company gateway.")}</p>
        <code>{digest.match(/.{1,2}/g)?.join(":")}</code>
      </div>
      <button className="primary" onClick={trust}>
        {tr("Confiar e conectar", "Trust and connect")}
      </button>
    </section>
  );
}

function Details({ id: profileId }: { id: string }) {
  const status = useStatus(profileId);
  const [now, setNow] = useState(Date.now());
  const [traffic, setTraffic] = useState<Traffic | null>(null);
  const [rate, setRate] = useState({ rx: 0, tx: 0 });
  const last = useRef<{ t: number; v: Traffic } | null>(null);

  useEffect(() => {
    const tick = async () => {
      setNow(Date.now());
      const v = await api.traffic(profileId).catch(() => null);
      if (v) {
        const t = Date.now();
        // O espaço isolado conta de 2 em 2 segundos: só recalcula quando chega um número novo ou passa disso.
        const same = last.current && last.current.v.rx_bytes === v.rx_bytes && last.current.v.tx_bytes === v.tx_bytes;
        if (same && t - last.current!.t < 2500) return setTraffic(v);
        if (last.current) {
          const dt = (t - last.current.t) / 1000;
          setRate({ rx: (v.rx_bytes - last.current.v.rx_bytes) / dt, tx: (v.tx_bytes - last.current.v.tx_bytes) / dt });
        }
        last.current = { t, v };
      }
      setTraffic(v);
    };
    tick();
    const id = setInterval(tick, 1000);
    return () => clearInterval(id);
  }, []);

  const up = status.since ? formatDuration(now / 1000 - status.since) : "—";
  const cells = [
    { icon: "clock" as const, label: tr("Tempo conectado", "Time connected"), value: up, sub: status.expires_at ? tr(`Sessão acaba em ${formatDuration(status.expires_at - now / 1000)}`, `Session ends in ${formatDuration(status.expires_at - now / 1000)}`) : "" },
    { icon: "arrowDown" as const, label: tr("Recebido", "Received"), value: traffic ? formatBytes(traffic.rx_bytes) : "—", sub: traffic ? formatRate(rate.rx) : "" },
    { icon: "arrowUp" as const, label: tr("Enviado", "Sent"), value: traffic ? formatBytes(traffic.tx_bytes) : "—", sub: traffic ? formatRate(rate.tx) : "" },
    { icon: "globe" as const, label: tr("IP na VPN", "VPN IP"), value: status.ip ?? "—", mono: true },
    { icon: "server" as const, label: "DNS", value: status.dns.length ? status.dns.join(", ") : tr("Do sistema", "From the system"), mono: status.dns.length > 0 },
    { icon: "network" as const, label: "Interface", value: status.iface ?? "—", mono: true },
  ];
  return (
    <section className="details">
      {cells.map((c) => (
        <div key={c.label} className="detail">
          <span className="detail-label">
            <Icon name={c.icon} size={13} /> {c.label}
          </span>
          <span className={`detail-value ${c.mono ? "mono" : ""}`}>{c.value}</span>
          {c.sub && <span className="detail-sub">{c.sub}</span>}
        </div>
      ))}
    </section>
  );
}

