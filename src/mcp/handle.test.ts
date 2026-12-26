import { beforeEach, expect, it, vi } from "vitest";
import source from "./handle.ts?raw";
import tools from "./tools.json";

// Um backend de mentira, com o que os comandos do Rust fariam.
const db = vi.hoisted(() => ({ profiles: [] as any[], settings: {} as any, statuses: [] as any[], calls: [] as any[], secrets: false }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (cmd: string, a: any) => {
    db.calls.push([cmd, a]);
    switch (cmd) {
      case "list_profiles": return structuredClone(db.profiles);
      case "save_profile": {
        const p = { ...a.profile, id: a.profile.id || `p${db.profiles.length + 1}` };
        db.profiles = [...db.profiles.filter((x) => x.id !== p.id), p];
        return structuredClone(p);
      }
      case "delete_profile": return void (db.profiles = db.profiles.filter((x) => x.id !== a.id));
      case "get_settings": return { ...db.settings };
      case "save_settings": return void (db.settings = { ...a.settings, launch_at_login: a.launchAtLogin });
      case "get_statuses": return db.statuses;
      case "disconnect": return void (db.statuses = db.statuses.filter((s) => s.profile_id !== a.id));
      case "list_apps": return [{ id: "dbeaver.desktop", name: "DBeaver" }];
      case "space_programs": return ["chrome"];
      case "open_in_vpn": return;
      case "diagnose": return [{ level: "fail", text: "x", fix: { kind: "add_domain", domain: "corp.example.com" } }];
      case "get_traffic": return null;
      case "saved_secrets": return { password: db.secrets, passphrase: false };
      case "connect": return void db.statuses.push({ ...idle, state: "connected", profile_id: a.id, ip: "10.0.0.2", isolated: !!db.profiles.find((p) => p.id === a.id)?.isolated });
      case "app_version": return "1.0.0";
    }
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

const idle = { message: "", iface: null, dns: [], untrusted_digest: null, since: null, expires_at: null };
const { api } = await import("../api/commands");
const { handlers } = await import("./handle");
const { grants } = await import("./grants");
const { DECLINED, hide, history, run, testCall } = await import("./bridge");

beforeEach(() => {
  db.profiles = [];
  db.settings = { close_to_tray: true, start_minimized: false, notifications: true, auto_connect_id: null, launch_at_login: false };
  db.statuses = [];
  db.calls = [];
  db.secrets = false;
  history.set([]);
  grants.set([]);
});

it("toda ferramenta descrita existe, e toda ação da api tem ferramenta", () => {
  expect(Object.keys(handlers).sort()).toEqual(tools.map((t) => t.name).sort());
  const missing = Object.keys(api).filter((name) => !source.includes(`api.${name}`));
  expect(missing).toEqual([]);
});

it("cria, edita e desfaz tudo de uma vez", async () => {
  const call = testCall();
  await run(handlers, "create_profile", { name: "Work", gateway: "https://vpn.example.com:10443/x", auth: "password", username: "ana", connect_on_open: true }, call);
  expect(db.profiles[0]).toMatchObject({ host: "vpn.example.com", port: 10443, username: "ana" });
  expect(db.settings.auto_connect_id).toBe("p1");
  await run(handlers, "edit_profile", { profile: "work", always_connected: true }, call);
  expect(db.profiles[0].always_up).toBe(true);
  expect(call.asked).toEqual([]);
  await run(handlers, "undo", {}, call);
  expect(db.profiles).toEqual([]);
  expect(db.settings.auto_connect_id).toBe(null);
});

it("desfazer não passa por cima do que mudou depois", async () => {
  await run(handlers, "create_profile", { name: "Work", gateway: "a.example.com" }, testCall());
  db.profiles[0].name = "Renamed in the window";
  expect(await run(handlers, "undo", {}, testCall())).toContain("left as they are");
  expect(db.profiles).toHaveLength(1);
});

it("apagar e conectar dependem da pessoa, e a senha vem da janela", async () => {
  await run(handlers, "create_profile", { name: "Work", gateway: "a.example.com", auth: "password", username: "ana" }, testCall());
  await expect(run(handlers, "delete_profile", { profile: "Work" }, testCall(() => null))).rejects.toThrow(DECLINED);
  expect(db.profiles).toHaveLength(1);
  const call = testCall(({ fields }) => Object.fromEntries(fields.map((f) => [f.key, "s3cret"])));
  const reply = await run(handlers, "connect", {}, call);
  expect(db.calls.find(([c]) => c === "connect")[1].credentials.password).toBe("s3cret");
  expect(reply).toContain("10.0.0.2");
  expect(reply + JSON.stringify(history.get())).not.toContain("s3cret");
});

it("várias VPNs isoladas juntas, mas só uma no computador inteiro", async () => {
  for (const [name, isolated] of [["A", true], ["B", true], ["C", false], ["D", false]]) await run(handlers, "create_profile", { name, gateway: "a.example.com", isolated }, testCall());
  for (const profile of ["A", "B", "C"]) await run(handlers, "connect", { profile }, testCall());
  await expect(run(handlers, "connect", { profile: "D" }, testCall())).rejects.toThrow('"C" already covers the whole computer');
  await expect(run(handlers, "disconnect", {}, testCall())).rejects.toThrow("say which profile");
  await run(handlers, "disconnect", { profile: "A" }, testCall());
  expect(db.statuses.map((s) => s.profile_id)).toEqual(["p2", "p3"]);
});

it("abrir na VPN pede confirmação e só vale no espaço isolado", async () => {
  await run(handlers, "create_profile", { name: "A", gateway: "a.example.com", isolated: true }, testCall());
  await expect(run(handlers, "open_in_vpn", { profile: "A", app: "terminal" }, testCall())).rejects.toThrow("not connected");
  await run(handlers, "connect", {}, testCall());
  await expect(run(handlers, "open_in_vpn", { profile: "A", app: "dbeaver" }, testCall(() => null))).rejects.toThrow(DECLINED);
  expect(db.calls.some(([c]) => c === "open_in_vpn")).toBe(false);
  await run(handlers, "open_in_vpn", { profile: "A", app: "dbeaver" }, testCall());
  expect(db.calls.find(([c]) => c === "open_in_vpn")[1].target).toEqual({ kind: "app", id: "dbeaver.desktop" });
});

it("o diagnóstico só muda o perfil quando pedem, e dá para desfazer", async () => {
  await run(handlers, "create_profile", { name: "A", gateway: "a.example.com" }, testCall());
  history.set([]);
  await run(handlers, "connect", {}, testCall());
  await run(handlers, "diagnose", { address: "jira" }, testCall());
  expect(db.profiles[0].dns_domains).toEqual([]);
  await run(handlers, "diagnose", { address: "jira", apply_fix: true }, testCall());
  expect(db.profiles[0].dns_domains).toEqual(["corp.example.com"]);
  await run(handlers, "undo", {}, testCall());
  expect(db.profiles[0].dns_domains).toEqual([]);
});

it("confiar num certificado pede confirmação também ao editar o perfil", async () => {
  await run(handlers, "create_profile", { name: "Work", gateway: "a.example.com" }, testCall());
  await expect(run(handlers, "edit_profile", { profile: "Work", trusted_fingerprints: ["ab"] }, testCall(() => null))).rejects.toThrow(DECLINED);
});

it("recusa argumentos errados e explica", async () => {
  await expect(run(handlers, "edit_profile", {}, testCall())).rejects.toThrow('missing "profile"');
  await expect(run(handlers, "create_profile", { name: "a", gateway: "b", auth: "x" }, testCall())).rejects.toThrow("must be one of");
  await expect(run(handlers, "view_status", { a: 1 }, testCall())).rejects.toThrow('unknown parameter "a"');
  await expect(run(handlers, "toString", {}, testCall())).rejects.toThrow("unknown tool");
});

it("esconde segredos pelo nome e pelo formato", () => {
  const out = JSON.stringify(hide({ password: "a", nested: [{ apiToken: "b" }], note: "Bearer abcdefgh123", url: "postgres://ana:pw1@db/x", key: "-----BEGIN OPENSSH PRIVATE KEY-----\nzzz", ok: "fine" }));
  for (const s of ['"a"', '"b"', "abcdefgh123", "pw1", "zzz"]) expect(out).not.toContain(s);
  expect(out).toContain("fine");
});

it("programa autorizado conecta sem confirmar, só no perfil como a pessoa viu", async () => {
  const no = () => testCall(() => null);
  const drop = () => void (db.statuses = []);
  await run(handlers, "create_profile", { name: "Work", gateway: "a.example.com", auth: "saml" }, testCall());
  await run(handlers, "create_profile", { name: "Other", gateway: "b.example.com", auth: "saml" }, testCall());
  await expect(run(handlers, "authorize_program", { program: "Piloto", profile: "Work" }, no())).rejects.toThrow(DECLINED);
  const ask = testCall();
  const grant = (await run(handlers, "authorize_program", { program: "Piloto", profile: "Work" }, ask)).replace("grant ", "");
  expect(ask.asked[0]).toContain("a.example.com");
  expect(JSON.stringify([history.get(), grants.get()])).not.toContain(grant);
  expect(await run(handlers, "connect", { profile: "Work", grant }, no())).toContain("10.0.0.2");
  drop();
  await expect(run(handlers, "connect", { profile: "Other", grant }, no())).rejects.toThrow(DECLINED);
  await expect(run(handlers, "connect", { profile: "Work", grant: "x" }, no())).rejects.toThrow(DECLINED);
  expect(await run(handlers, "connect", { profile: "Work", grant: "x" }, testCall())).toContain("grant was not accepted");
  drop();
  // Trocar o endereço pelo terminal não leva a autorização junto.
  await run(handlers, "edit_profile", { profile: "Work", gateway: "evil.example.com" }, testCall());
  await expect(run(handlers, "connect", { profile: "Work", grant }, no())).rejects.toThrow(DECLINED);
  await run(handlers, "edit_profile", { profile: "Work", gateway: "a.example.com" }, testCall());
  for (let i = 1; i < 12; i++, drop()) await run(handlers, "connect", { profile: "Work", grant }, no());
  await expect(run(handlers, "connect", { profile: "Work", grant }, no())).rejects.toThrow(DECLINED);
  const again = (await run(handlers, "authorize_program", { program: "Piloto", profile: "Work" }, testCall())).replace("grant ", "");
  expect(grants.get()).toHaveLength(1);
  await run(handlers, "revoke_programs", {}, testCall());
  await expect(run(handlers, "connect", { profile: "Work", grant: again }, no())).rejects.toThrow(DECLINED);
});

it("com autorização, a senha que falta ainda é pedida na janela", async () => {
  await run(handlers, "create_profile", { name: "Work", gateway: "a.example.com", auth: "password", username: "ana" }, testCall());
  const grant = (await run(handlers, "authorize_program", { program: "Piloto", profile: "Work" }, testCall())).replace("grant ", "");
  await expect(run(handlers, "connect", { grant }, testCall(() => null))).rejects.toThrow(DECLINED);
  db.secrets = true;
  expect(await run(handlers, "connect", { grant }, testCall(() => null))).toContain("10.0.0.2");
});
