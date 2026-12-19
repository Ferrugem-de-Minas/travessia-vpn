import { useEffect, useRef, useState } from "react";
import { api, errorText } from "../api/commands";
import type { Profile, Traffic } from "../api/types";
import { Icon } from "../components/Icon";
import { formatBytes, formatDuration, formatRate } from "../lib/format";
import { authIcon, authLabel, stateLabel, tone } from "../lib/labels";
import { useApp } from "../state/store";
import { LogPanel } from "./LogPanel";

export function ConnectionView({ profile }: { profile: Profile }) {
  const status = useApp((s) => s.status);
  const edit = useApp((s) => s.edit);
  const autoId = useApp((s) => s.settings?.auto_connect_id);
  const mine = !status.profile_id || status.profile_id === profile.id;
  const state = mine ? status.state : "idle";
  const otherBusy = !mine && !["idle", "error"].includes(status.state);
  const free = state === "idle" || state === "error";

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
              <span className="chip accent" title="Reconecta sozinho se cair">
                <Icon name="infinity" size={12} /> Sempre conectado
              </span>
            )}
            {autoId === profile.id && <span className="chip">Conecta ao abrir</span>}
          </div>
        </div>
        <button className="ghost" onClick={() => edit(profile)} disabled={!free && mine}>
          <Icon name="edit" size={14} /> Editar
        </button>
      </header>

      <Hero profile={profile} state={state} otherBusy={otherBusy} />

      {mine && state === "error" && status.untrusted_digest && <CertTrust profile={profile} digest={status.untrusted_digest} />}
      {mine && (state === "connected" || state === "reconnecting") && <Details />}

      <LogPanel />
    </div>
  );
}

function Hero({ profile, state, otherBusy }: { profile: Profile; state: string; otherBusy: boolean }) {
  const status = useApp((s) => s.status);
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

  const message = otherBusy ? "Outro perfil está conectado. Desconecte-o antes." : status.message !== stateLabel[status.state] ? status.message : "";

  const go = async () => {
    setBusy(true);
    try {
      if (free) {
        log(`Conectando em ${profile.host}:${profile.port}...`);
        await api.connect(profile.id, creds);
        setCreds((c) => ({ ...c, password: "", otp: "", passphrase: "" }));
        if (creds.remember && (creds.password || creds.passphrase)) setSaved(await api.savedSecrets(profile.id));
      } else {
        await api.disconnect();
      }
    } catch (e) {
      notify(errorText(e), "error");
      log(errorText(e), "error");
    } finally {
      setBusy(false);
    }
  };

  const label = free ? "Conectar" : state === "connected" ? "Desconectar" : state === "disconnecting" ? "Desconectando…" : "Cancelar";

  return (
    <section className={`hero ${t}`}>
      <div className="hero-main">
        <div className={`orb ${t}`} aria-hidden="true">
          <span className="orb-ring" />
          <Icon name={t === "on" ? "shieldCheck" : t === "err" ? "alert" : "shield"} size={30} />
        </div>
        <div className="hero-text">
          <div className="hero-state">{otherBusy ? "Indisponível" : stateLabel[state as keyof typeof stateLabel]}</div>
          {message && <div className="hero-msg">{message}</div>}
          {state === "connected" && status.ip && (
            <div className="hero-ip">
              IP na VPN <span className="mono">{status.ip}</span>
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
              <span>Usuário</span>
              <input value={profile.username} readOnly className="readonly" tabIndex={-1} />
            </label>
          )}
          {profile.auth === "password" && (
            <label className="field">
              <span>Senha</span>
              <input
                type="password"
                autoComplete="off"
                value={creds.password}
                placeholder={saved.password ? "Guardada no cofre" : "Senha da VPN"}
                onChange={(e) => setCreds({ ...creds, password: e.target.value })}
              />
            </label>
          )}
          {profile.auth === "certificate" && (
            <label className="field">
              <span>Passphrase da chave</span>
              <input
                type="password"
                autoComplete="off"
                value={creds.passphrase}
                placeholder={saved.passphrase ? "Guardada no cofre" : "Se a chave tiver"}
                onChange={(e) => setCreds({ ...creds, passphrase: e.target.value })}
              />
            </label>
          )}
          {profile.ask_otp && (
            <label className="field otp">
              <span>Código de verificação</span>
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
              Guardar no cofre do sistema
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
      notify("Certificado marcado como confiável neste perfil.");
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
        <strong>Certificado do gateway não reconhecido</strong>
        <p>Confira com a TI se esta impressão digital (SHA-256) é a do gateway da empresa antes de confiar.</p>
        <code>{digest.match(/.{1,2}/g)?.join(":")}</code>
      </div>
      <button className="primary" onClick={trust}>
        Confiar e conectar
      </button>
    </section>
  );
}

function Details() {
  const status = useApp((s) => s.status);
  const [now, setNow] = useState(Date.now());
  const [traffic, setTraffic] = useState<Traffic | null>(null);
  const [rate, setRate] = useState({ rx: 0, tx: 0 });
  const last = useRef<{ t: number; v: Traffic } | null>(null);

  useEffect(() => {
    const tick = async () => {
      setNow(Date.now());
      const v = await api.traffic().catch(() => null);
      if (v) {
        const t = Date.now();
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
    { icon: "clock" as const, label: "Tempo conectado", value: up },
    { icon: "arrowDown" as const, label: "Recebido", value: traffic ? formatBytes(traffic.rx_bytes) : "—", sub: traffic ? formatRate(rate.rx) : "" },
    { icon: "arrowUp" as const, label: "Enviado", value: traffic ? formatBytes(traffic.tx_bytes) : "—", sub: traffic ? formatRate(rate.tx) : "" },
    { icon: "globe" as const, label: "IP na VPN", value: status.ip ?? "—", mono: true },
    { icon: "server" as const, label: "DNS", value: status.dns.length ? status.dns.join(", ") : "Do sistema", mono: status.dns.length > 0 },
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

