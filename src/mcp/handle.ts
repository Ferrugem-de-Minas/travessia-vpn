/** O que cada ferramenta do MCP faz. Usa a mesma api e a mesma store das telas. */
import { api } from "../api/commands";
import { emptyProfile, FREE_STATES, type Credentials, type Profile, type SpaceTarget, type Status } from "../api/types";
import { splitGateway } from "../lib/format";
import { tr } from "../lib/i18n";
import { applyFix } from "../lib/fix";
import { idleStatus, useApp } from "../state/store";
import { absolute, find, restore, show, undoLast, type Args, type Call, type Handler } from "./bridge";
import { authorize, MAX_PER_HOUR, revoke, use } from "./grants";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const profileOf = async (wanted: string) => find(await api.listProfiles(), wanted, (p) => [p.id, p.name], "profile");
const statusOf = async (id: string): Promise<Status> => (await api.statuses()).find((s) => s.profile_id === id) ?? idleStatus(id);
const getProfile = async (id: string) => (await api.listProfiles()).find((p) => p.id === id);

async function refresh() {
  await useApp.getState().loadProfiles();
  await useApp.getState().refreshSettings();
}

async function setAutoConnect(id: string | null) {
  const { launch_at_login, ...rest } = await api.settings();
  await api.saveSettings({ ...rest, auto_connect_id: id }, launch_at_login);
}

function apply(p: Profile, a: Args): Profile {
  const next = { ...p };
  if (a.gateway !== undefined) {
    const { host, port } = splitGateway(a.gateway);
    next.host = host;
    if (port) next.port = port;
  }
  const fields: Record<string, keyof Profile> = {
    name: "name",
    port: "port",
    realm: "realm",
    auth: "auth",
    username: "username",
    ask_verification_code: "ask_otp",
    certificate_path: "cert_path",
    key_path: "key_path",
    login_window: "login_mode",
    saml_port: "saml_port",
    trusted_fingerprints: "trusted_certs",
    use_vpn_dns: "set_dns",
    use_vpn_routes: "set_routes",
    all_internet_through_vpn: "half_internet_routes",
    always_connected: "always_up",
    isolated: "isolated",
    isolated_internet: "direct_internet",
    split_dns: "split_dns",
    company_domains: "dns_domains",
    session_hours: "session_hours",
  };
  for (const [arg, field] of Object.entries(fields)) {
    if (a[arg] !== undefined) Object.assign(next, { [field]: a[arg] });
  }
  for (const path of [a.certificate_path, a.key_path]) if (path) absolute(path);
  return next;
}

const describe = (p: Profile, autoId: string | null, saved: { password: boolean; passphrase: boolean }) =>
  show({
    id: p.id,
    name: p.name,
    gateway: p.host,
    port: p.port,
    realm: p.realm,
    auth: p.auth,
    username: p.username,
    ask_verification_code: p.ask_otp,
    certificate_path: p.cert_path,
    key_path: p.key_path,
    login_window: p.login_mode,
    saml_port: p.saml_port,
    trusted_fingerprints: p.trusted_certs,
    use_vpn_dns: p.set_dns,
    use_vpn_routes: p.set_routes,
    all_internet_through_vpn: p.half_internet_routes,
    always_connected: p.always_up,
    isolated: p.isolated,
    isolated_internet: p.direct_internet,
    split_dns: p.split_dns,
    company_domains: p.dns_domains,
    session_hours: p.session_hours,
    connect_on_open: autoId === p.id,
    saved_in_vault: [saved.password && "password login", saved.passphrase && "key"].filter(Boolean).join(", "),
  });

/** Novas impressões digitais mudam em quem o app confia: só com a pessoa conferindo. */
async function confirmTrust(before: string[], after: string[], host: string, call: Call) {
  const added = after.filter((d) => !before.includes(d));
  if (added.length) await call.confirm(tr(`Confiar neste certificado de ${host}?`, `Trust this certificate from ${host}?`), added, tr("Confiar", "Trust"));
}

async function save(before: Profile | null, args: Args, call: Call): Promise<string> {
  const draft = apply(before ?? emptyProfile(), args);
  await confirmTrust(before?.trusted_certs ?? [], draft.trusted_certs, draft.host, call);
  const autoBefore = (await api.settings()).auto_connect_id;
  const saved = await api.saveProfile(draft);
  if (args.connect_on_open === true) await setAutoConnect(saved.id);
  else if (args.connect_on_open === false && autoBefore === saved.id) await setAutoConnect(null);
  const autoAfter = (await api.settings()).auto_connect_id;
  await refresh();
  call.done(
    before ? tr(`Perfil "${saved.name}" editado`, `Profile "${saved.name}" edited`) : tr(`Perfil "${saved.name}" criado`, `Profile "${saved.name}" created`),
    restore(
      async () => [await getProfile(saved.id), (await api.settings()).auto_connect_id],
      [saved, autoAfter],
      async () => {
        if (before) await api.saveProfile(before);
        else await api.deleteProfile(saved.id);
        if (autoAfter !== autoBefore) await setAutoConnect(autoBefore);
        await refresh();
      },
    ),
  );
  return `${before ? "edited" : "created"}:\n${describe(saved, autoAfter, await api.savedSecrets(saved.id))}`;
}

/** As conexões em andamento e as que falharam, ou só a de um perfil. */
async function status(id?: string): Promise<string> {
  const [statuses, profiles] = await Promise.all([api.statuses(), api.listProfiles()]);
  const wanted = id ? [await statusOf(id)] : statuses;
  if (!wanted.length) return "state: idle. No VPN is connected.";
  return (await Promise.all(wanted.map((s) => describeStatus(s, profiles)))).join("\n");
}

async function describeStatus(s: Status, profiles: Profile[]): Promise<string> {
  const id = s.profile_id ?? "";
  const [traffic, programs] = await Promise.all([api.traffic(id), s.isolated ? api.spacePrograms(id) : []]);
  return show({
    state: s.state,
    message: s.message,
    profile: profiles.find((p) => p.id === s.profile_id)?.name,
    applies_to: s.isolated ? "only the apps opened in its isolated space" : "the whole computer",
    apps_in_isolated_space: programs,
    vpn_ip: s.ip,
    interface: s.iface,
    dns: s.dns,
    connected_since: s.since ? new Date(s.since < 1e12 ? s.since * 1000 : s.since).toISOString() : null,
    session_ends_at: s.expires_at ? new Date(s.expires_at * 1000).toISOString() : null,
    received_bytes: traffic?.rx_bytes,
    sent_bytes: traffic?.tx_bytes,
    refused_certificate_fingerprint: s.untrusted_digest,
  });
}

/** Espera a conexão terminar de subir (ou de cair). */
async function settle(id: string, seconds: number, call: Call) {
  const until = Date.now() + seconds * 1000;
  // O estado muda logo depois do comando; sem esta folga, o "idle" de antes passaria por resultado.
  await sleep(300);
  while (Date.now() < until && !call.cancelled()) {
    const { state } = await statusOf(id);
    if (FREE_STATES.includes(state) || state === "connected") return;
    await sleep(500);
  }
}

async function connect(args: Args, call: Call): Promise<string> {
  const all = await api.listProfiles();
  if (!args.profile && all.length !== 1) throw new Error(`say which profile to connect: ${all.map((p) => p.name).join("; ") || "there are none, use create_profile"}`);
  const p = args.profile ? await profileOf(args.profile) : all[0];
  const now = await statusOf(p.id);
  if (!FREE_STATES.includes(now.state)) throw new Error(`"${p.name}" is already ${now.state}`);
  const other = (await api.statuses()).find((s) => !s.isolated && !FREE_STATES.includes(s.state));
  if (!p.isolated && other) throw new Error(`"${all.find((x) => x.id === other.profile_id)?.name}" already covers the whole computer: disconnect it, or edit one of the profiles to be isolated`);
  const saved = await api.savedSecrets(p.id);
  const fields = [];
  if (p.auth === "password") fields.push({ key: "password", label: saved.password ? tr("Senha (vazio usa a guardada)", "Password (empty uses the saved one)") : tr("Senha da VPN", "VPN password"), secret: true, optional: saved.password });
  if (p.auth === "certificate") fields.push({ key: "passphrase", label: saved.passphrase ? tr("Senha da chave (vazio usa a guardada)", "Key passphrase (empty uses the saved one)") : tr("Senha da chave, se tiver", "Key passphrase, if it has one"), secret: true, optional: true });
  if (p.ask_otp && p.auth !== "saml") fields.push({ key: "otp", label: tr("Código de verificação", "Verification code") });
  useApp.getState().select(p.id);
  // Falta algo que só a pessoa sabe? Então ela é perguntada mesmo com autorização.
  const by = fields.every((f) => f.optional) ? await use(args.grant, p) : null;
  const typed: Credentials = by
    ? {}
    : await call.ask(tr(`Conectar à VPN "${p.name}"?`, `Connect to the VPN "${p.name}"?`), [`${p.host}:${p.port}`], tr("Conectar", "Connect"), fields);
  await api.connect(p.id, { ...typed, remember: true });
  call.done(tr(`Conexão com "${p.name}" iniciada${by ? ` por ${by}` : ""}`, `Connection to "${p.name}" started${by ? ` by ${by}` : ""}`));
  await settle(p.id, args.wait_seconds ?? 180, call);
  const after = await statusOf(p.id);
  const hint = after.untrusted_digest
    ? "\nThe gateway certificate is not recognized. The user can check the fingerprint; use trust_certificate."
    : after.state === "waiting_login"
      ? "\nWaiting for the user to finish the login in the browser. Use view_status later."
      : "";
  return (await status(p.id)) + hint + (args.grant && !by ? "\nThe grant was not accepted, so the user was asked. Use authorize_program to get another one." : "");
}

export const handlers: Record<string, Handler> = {
  authorize_program: async (args, call) => {
    const program = args.program.trim();
    if (!program) throw new Error("give the name of the program");
    const p = await profileOf(args.profile);
    await call.confirm(
      tr(`Deixar "${program}" conectar à VPN sem confirmar?`, `Let "${program}" connect to the VPN without confirming?`),
      [
        `${p.name}, ${p.host}:${p.port}`,
        tr(`Até ${MAX_PER_HOUR} vezes por hora. Se a configuração mudar, volta a perguntar.`, `Up to ${MAX_PER_HOUR} times per hour. If the settings change, it asks again.`),
        tr("Para retirar: botão Claude.", "To take it back: Claude button."),
      ],
      tr("Autorizar", "Allow"),
    );
    const code = await authorize(program, p.name, p);
    call.done(tr(`"${program}" autorizado: ${p.name}`, `"${program}" allowed: ${p.name}`));
    return `grant ${code}`;
  },

  revoke_programs: async (args, call) => {
    const n = revoke(args.program);
    if (n) call.done(tr(`${n} ${n === 1 ? "autorização retirada" : "autorizações retiradas"}`, `${n} ${n === 1 ? "permission" : "permissions"} removed`));
    return `revoked ${n}`;
  },

  view_status: () => status(),

  list_profiles: async () => {
    const [profiles, settings] = await Promise.all([api.listProfiles(), api.settings()]);
    const list = await Promise.all(profiles.map(async (p) => describe(p, settings.auto_connect_id, await api.savedSecrets(p.id))));
    return list.join("\n") || "There are no profiles. Use create_profile.";
  },

  create_profile: (args, call) => save(null, args, call),
  edit_profile: async ({ profile, ...args }, call) => save(await profileOf(profile), args, call),

  delete_profile: async (args, call) => {
    const p = await profileOf(args.profile);
    const auto = (await api.settings()).auto_connect_id;
    await call.confirm(
      tr(`Apagar o perfil "${p.name}"?`, `Delete the profile "${p.name}"?`),
      [`${p.host}:${p.port}`, tr("A senha guardada também será apagada.", "The saved password will also be deleted.")],
      tr("Apagar", "Delete"),
    );
    await api.deleteProfile(p.id);
    await refresh();
    call.done(
      tr(`Perfil "${p.name}" apagado`, `Profile "${p.name}" deleted`),
      restore(() => getProfile(p.id), undefined, async () => {
        await api.saveProfile(p);
        if (auto === p.id) await setAutoConnect(p.id);
        await refresh();
      }),
    );
    return `deleted "${p.name}". undo brings the profile back, without the saved password`;
  },

  connect,

  disconnect: async (args, call) => {
    const profiles = await api.listProfiles();
    const active = (await api.statuses()).filter((s) => !FREE_STATES.includes(s.state));
    const nameOf = (s: Status) => profiles.find((p) => p.id === s.profile_id)?.name ?? "VPN";
    const wanted = args.profile ? await profileOf(args.profile) : null;
    const s = wanted ? active.find((x) => x.profile_id === wanted.id) : active[0];
    if (!s?.profile_id) return "the VPN is already disconnected";
    if (!wanted && active.length > 1) throw new Error(`say which profile to disconnect: ${active.map(nameOf).join("; ")}`);
    const name = nameOf(s);
    await call.confirm(tr(`Desconectar a VPN "${name}"?`, `Disconnect the VPN "${name}"?`), [], tr("Desconectar", "Disconnect"));
    await api.disconnect(s.profile_id);
    call.done(tr(`VPN "${name}" desconectada`, `VPN "${name}" disconnected`));
    await settle(s.profile_id, 20, call);
    return status(s.profile_id);
  },

  list_apps: async (args) => {
    const wanted = (args.search ?? "").toLowerCase();
    const apps = (await api.listApps()).filter((a) => a.name.toLowerCase().includes(wanted));
    return apps.map((a) => `${a.name} (${a.id})`).join("\n") || "no app found";
  },

  open_in_vpn: async (args, call) => {
    const p = await profileOf(args.profile);
    const s = await statusOf(p.id);
    if (s.state !== "connected") throw new Error(`"${p.name}" is not connected: use connect first`);
    if (!s.isolated) throw new Error(`"${p.name}" covers the whole computer: every app already uses it`);
    if (args.url !== undefined && args.app !== "browser") throw new Error('"url" only works with app "browser"');
    let target: SpaceTarget;
    let label: string = args.app;
    if (args.app === "terminal") target = { kind: "terminal" };
    else if (args.app === "browser") {
      target = { kind: "browser", url: args.url };
      label = tr("navegador", "browser");
    } else {
      const app = find(await api.listApps(), args.app, (a) => [a.id, a.name], "app");
      target = { kind: "app", id: app.id };
      label = app.name;
    }
    await call.confirm(tr(`Abrir ${label} na VPN "${p.name}"?`, `Open ${label} in the VPN "${p.name}"?`), args.url ? [args.url] : [], tr("Abrir", "Open"));
    await api.openInVpn(p.id, target);
    call.done(tr(`${label} aberto na VPN "${p.name}"`, `${label} opened in the VPN "${p.name}"`));
    return `opened. Apps now in the isolated space: ${(await api.spacePrograms(p.id)).join(", ")}`;
  },

  diagnose: async (args, call) => {
    const active = (await api.statuses()).filter((s) => s.state === "connected");
    if (!args.profile && active.length !== 1) throw new Error(active.length ? "several VPNs are connected: say which profile" : "no VPN is connected");
    const p = args.profile ? await profileOf(args.profile) : await profileOf(active[0].profile_id!);
    const steps = await api.diagnose(p.id, args.address ?? "");
    const lines = steps.map((s) => `[${s.level}] ${s.text}${s.fix ? ` (fix: ${JSON.stringify(s.fix)})` : ""}`);
    const fixes = steps.flatMap((s) => (s.fix ? [s.fix] : []));
    if (!args.apply_fix || !fixes.length) return lines.join("\n") + (fixes.length ? "\nCall again with apply_fix to change the profile." : "");
    const after = await api.saveProfile(fixes.reduce(applyFix, p));
    await refresh();
    call.done(
      tr(`Perfil "${p.name}" corrigido`, `Profile "${p.name}" fixed`),
      restore(() => getProfile(p.id), after, async () => {
        await api.saveProfile(p);
        await refresh();
      }),
    );
    return `${lines.join("\n")}\nThe profile was fixed. It applies after disconnecting and connecting again.`;
  },

  trust_certificate: async (args, call) => {
    const refused = (await api.statuses()).filter((x) => x.untrusted_digest);
    const wanted = args.profile ? await profileOf(args.profile) : null;
    if (!wanted && refused.length > 1) throw new Error("more than one certificate was refused: say which profile");
    const s = wanted ? refused.find((x) => x.profile_id === wanted.id) : refused[0];
    const before = s?.profile_id ? await getProfile(s.profile_id) : undefined;
    if (!s?.untrusted_digest || !before) throw new Error("no certificate was refused in the last connection");
    await call.confirm(
      tr(`Confiar neste certificado de ${before.host}?`, `Trust this certificate from ${before.host}?`),
      [s.untrusted_digest, tr("Confira a impressão digital com a TI da empresa.", "Check the fingerprint with your company's IT team.")],
      tr("Confiar", "Trust"),
    );
    const after = await api.trustCertificate(before.id, s.untrusted_digest);
    await refresh();
    call.done(
      tr(`Certificado de ${before.host} confiável`, `Certificate from ${before.host} trusted`),
      restore(() => getProfile(before.id), after, async () => {
        await api.saveProfile(before);
        await refresh();
      }),
    );
    return args.connect ? connect({ profile: before.id }, call) : `trusted. Use connect to connect to "${before.name}"`;
  },

  forget_password: async (args, call) => {
    const p = await profileOf(args.profile);
    const saved = await api.savedSecrets(p.id);
    if (!saved.password && !saved.passphrase) return `"${p.name}" has no saved password`;
    await call.confirm(tr(`Apagar a senha guardada de "${p.name}"?`, `Delete the saved password of "${p.name}"?`), [], tr("Apagar", "Delete"));
    await api.forgetSecrets(p.id);
    call.done(tr(`Senha de "${p.name}" apagada do cofre`, `Password of "${p.name}" deleted from the vault`));
    return "deleted from the system vault";
  },

  view_log: async (args) => {
    const lines = useApp.getState().logs.filter((l) => !args.only_problems || l.level !== "info").slice(-(args.lines ?? 100));
    return lines.map((l) => `${new Date(l.at).toLocaleTimeString("en-GB")} ${l.level === "info" ? "" : `[${l.level}] `}${l.line}`).join("\n") || "the log is empty";
  },

  clear_log: async (_, call) => {
    const { logs, clearLogs } = useApp.getState();
    clearLogs();
    call.done(tr("Registro limpo", "Log cleared"), async () => {
      useApp.setState({ logs: [...logs, ...useApp.getState().logs] });
      return true;
    });
    return "cleared";
  },

  check_system: async () => {
    const env = await api.environment();
    useApp.setState({ env });
    const missing = [
      !env.openfortivpn_version && "openfortivpn is not installed: sudo apt install openfortivpn",
      !env.pkexec_installed && "pkexec is not installed: sudo apt install pkexec",
      !env.helper_installed && "the connection component is missing: install the .deb package, or run sudo ./scripts/instalar-helper.sh in the project folder",
      !env.slirp4netns_installed && "slirp4netns is not installed, so isolated spaces have no normal internet: sudo apt install slirp4netns",
      env.helper_outdated && "the connection component is outdated: install the .deb package, or run sudo ./scripts/instalar-helper.sh in the project folder",
    ].filter(Boolean);
    return `${show(env)}\n${missing.join("\n") || "Everything is ready."}`;
  },

  view_settings: async () => {
    const [{ auto_connect_id, ...s }, version, profiles] = await Promise.all([api.settings(), api.version(), api.listProfiles()]);
    return show({ ...s, connect_on_open_profile: profiles.find((p) => p.id === auto_connect_id)?.name ?? "none", version });
  },

  edit_settings: async ({ connect_on_open_profile: auto, ...args }, call) => {
    const before = await api.settings();
    const after = { ...before, ...args };
    if (auto !== undefined) after.auto_connect_id = auto === "none" ? null : (await profileOf(auto)).id;
    const write = async ({ launch_at_login, ...rest }: typeof before) => {
      await api.saveSettings(rest, launch_at_login);
      await refresh();
    };
    await write(after);
    call.done(tr("Preferências alteradas", "Preferences changed"), restore(api.settings, await api.settings(), () => write(before)));
    return handlers.view_settings({}, call);
  },

  export_profiles: async (args, call) => {
    const path = absolute(args.path);
    await call.confirm(
      tr("Exportar os perfis para este arquivo?", "Export the profiles to this file?"),
      [path, tr("Se o arquivo já existir, será substituído. As senhas não vão junto.", "If the file already exists, it will be replaced. Passwords are not included.")],
      tr("Exportar", "Export"),
    );
    const n = await api.exportProfiles(path);
    call.done(tr(`${n} perfil(is) exportado(s) para ${path}`, `${n} profile(s) exported to ${path}`));
    return `${n} profile(s) exported to ${path}, without passwords`;
  },

  import_profiles: async (args, call) => {
    const before = new Set((await api.listProfiles()).map((p) => p.id));
    const n = await api.importProfiles(absolute(args.path));
    const added = (await api.listProfiles()).filter((p) => !before.has(p.id));
    await refresh();
    if (n) {
      call.done(
        tr(`${n} perfil(is) importado(s)`, `${n} profile(s) imported`),
        restore(async () => (await api.listProfiles()).filter((p) => added.some((a) => a.id === p.id)), added, async () => {
          for (const p of added) await api.deleteProfile(p.id);
          await refresh();
        }),
      );
    }
    return n ? `imported: ${added.map((p) => p.name).join("; ")}` : "there are no new profiles in the file";
  },

  open_profile: async (args) => {
    const p = await profileOf(args.profile);
    useApp.getState().select(p.id);
    return `showing "${p.name}"`;
  },

  undo: undoLast,
};
