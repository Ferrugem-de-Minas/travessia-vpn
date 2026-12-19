// Interface do Travessia. Fala com o backend em Rust pelos comandos e eventos do Tauri.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const state = {
  profiles: [],
  selected: null,   // id do perfil aberto
  editing: null,    // perfil em edição (null = novo)
  status: { state: "idle", message: "Desconectado" },
};

const LABELS = {
  idle: "Desconectado",
  waiting_login: "Aguardando login",
  exchanging: "Validando login",
  authorizing: "Aguardando permissão",
  connecting: "Conectando",
  connected: "Conectado",
  disconnecting: "Desconectando",
  error: "Não conectado",
};
const BUSY = ["waiting_login", "exchanging", "authorizing", "connecting", "disconnecting"];

// ---------- perfis ----------
async function loadProfiles() {
  state.profiles = await invoke("list_profiles");
  if (!state.profiles.find((p) => p.id === state.selected)) {
    state.selected = state.profiles[0]?.id ?? null;
  }
  render();
}

function selected() {
  return state.profiles.find((p) => p.id === state.selected) || null;
}

function renderList() {
  const ul = $("profile-list");
  ul.innerHTML = "";
  for (const p of state.profiles) {
    const li = document.createElement("li");
    li.className = p.id === state.selected ? "active" : "";
    const live = state.status.profile_id === p.id && state.status.state === "connected";
    li.innerHTML = `<span class="pdot ${live ? "on" : ""}"></span><span class="pname"></span>`;
    li.querySelector(".pname").textContent = p.name;
    li.onclick = () => { state.selected = p.id; state.editing = null; showView("panel"); render(); };
    ul.appendChild(li);
  }
}

function showView(v) {
  for (const id of ["empty", "panel", "editor"]) $(id).classList.toggle("hidden", id !== v);
}

function render() {
  renderList();
  if (!$("editor").classList.contains("hidden")) return;
  const p = selected();
  if (!p) { showView("empty"); return; }
  showView("panel");
  $("p-title").textContent = p.name;
  $("p-host").textContent = `${p.host}:${p.port}${p.realm ? "  ·  realm " + p.realm : ""}`;
  renderStatus();
}

// ---------- status ----------
function fmtDuration(sec) {
  const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60;
  return (h ? h + "h " : "") + String(m).padStart(2, "0") + "m " + String(s).padStart(2, "0") + "s";
}

function renderStatus() {
  const st = state.status;
  const p = selected();
  const mine = !st.profile_id || (p && st.profile_id === p.id);
  const s = mine ? st.state : "idle";

  $("st-label").textContent = LABELS[s] || s;
  let msg = mine ? st.message || "" : "Outro perfil está em uso.";
  if (msg === LABELS[s]) msg = "";
  $("st-msg").textContent = msg;
  const dot = $("dot");
  dot.className = "dot " + (s === "connected" ? "on" : s === "error" ? "err" : BUSY.includes(s) ? "busy" : "idle");

  let extra = "";
  if (s === "connected") {
    if (st.ip) extra += `IP na VPN: ${st.ip}`;
    if (st.since) extra += `${extra ? "  ·  " : ""}há ${fmtDuration(Math.max(0, Math.floor(Date.now() / 1000) - st.since))}`;
  }
  $("st-extra").textContent = extra;

  const btn = $("btn-connect");
  const otherBusy = !mine && st.state !== "idle" && st.state !== "error";
  if (s === "idle" || s === "error") {
    btn.textContent = "Conectar";
    btn.classList.remove("stop");
    btn.disabled = otherBusy;
  } else if (s === "disconnecting") {
    btn.textContent = "Desconectando...";
    btn.disabled = true;
  } else {
    btn.textContent = s === "connected" ? "Desconectar" : "Cancelar";
    btn.classList.add("stop");
    btn.disabled = false;
  }

  const showCert = mine && s === "error" && st.untrusted_digest;
  $("cert-box").classList.toggle("hidden", !showCert);
  if (showCert) $("cert-digest").textContent = st.untrusted_digest;
  $("btn-edit").disabled = mine && s !== "idle" && s !== "error";
}

setInterval(() => { if (state.status.state === "connected") renderStatus(); }, 1000);

// ---------- registro ----------
function appendLog(line, level = "info") {
  const pre = $("log");
  const atBottom = pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 8;
  const row = document.createElement("div");
  if (level !== "info") row.className = level;
  const ts = document.createElement("span");
  ts.className = "ts";
  ts.textContent = new Date().toLocaleTimeString("pt-BR") + "  ";
  row.appendChild(ts);
  row.appendChild(document.createTextNode(line));
  pre.appendChild(row);
  while (pre.childNodes.length > 2000) pre.removeChild(pre.firstChild);
  if (atBottom) pre.scrollTop = pre.scrollHeight;
}

$("btn-clear-log").onclick = () => { $("log").innerHTML = ""; };
$("btn-copy-log").onclick = async () => {
  try { await navigator.clipboard.writeText($("log").innerText); appendLog("Registro copiado."); }
  catch { appendLog("Não consegui copiar o registro.", "warn"); }
};

// ---------- ações ----------
$("btn-connect").onclick = async () => {
  const p = selected();
  if (!p) return;
  const s = state.status.state;
  try {
    if (s === "idle" || s === "error") {
      appendLog(`Conectando em ${p.host}:${p.port}...`);
      await invoke("connect", { id: p.id });
    } else {
      await invoke("disconnect");
    }
  } catch (e) {
    appendLog(String(e), "error");
  }
};

$("btn-trust").onclick = async () => {
  const p = selected();
  const d = state.status.untrusted_digest;
  if (!p || !d) return;
  try {
    await invoke("trust_certificate", { id: p.id, digest: d });
    await loadProfiles();
    appendLog("Certificado marcado como confiável neste perfil.");
    await invoke("connect", { id: p.id });
  } catch (e) {
    appendLog(String(e), "error");
  }
};

// ---------- editor ----------
function openEditor(profile) {
  state.editing = profile;
  const f = $("form");
  f.reset();
  $("form-error").classList.add("hidden");
  $("ed-title").textContent = profile ? "Editar perfil" : "Novo perfil";
  $("btn-delete").classList.toggle("hidden", !profile);
  const p = profile || { name: "", host: "", port: 443, realm: "", saml_port: 8020, login_mode: "system", set_dns: true, set_routes: true, trusted_certs: [] };
  f.name.value = p.name;
  f.host.value = p.host;
  f.port.value = p.port;
  f.realm.value = p.realm || "";
  f.saml_port.value = p.saml_port;
  f.set_dns.checked = p.set_dns;
  f.set_routes.checked = p.set_routes;
  f.trusted_certs.value = (p.trusted_certs || []).join("\n");
  for (const r of f.login_mode) r.checked = r.value === p.login_mode;
  showView("editor");
  f.name.focus();
}

function cleanHost(v) {
  // Aceita colar "https://vpn.x.com:10443/remote/login" e separa host e porta.
  let host = v.trim(), port = null;
  host = host.replace(/^[a-z]+:\/\//i, "").split("/")[0];
  const m = host.match(/^(.*):(\d+)$/);
  if (m) { host = m[1]; port = Number(m[2]); }
  return { host, port };
}

$("form").onsubmit = async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  const { host, port } = cleanHost(f.host.value);
  const profile = {
    id: state.editing?.id || "",
    name: f.name.value,
    host,
    port: port || Number(f.port.value),
    realm: f.realm.value,
    saml_port: Number(f.saml_port.value) || 8020,
    login_mode: [...f.login_mode].find((r) => r.checked)?.value || "system",
    set_dns: f.set_dns.checked,
    set_routes: f.set_routes.checked,
    trusted_certs: f.trusted_certs.value.split(/\s+/).filter(Boolean),
  };
  try {
    const saved = await invoke("save_profile", { profile });
    state.selected = saved.id;
    state.editing = null;
    showView("panel");
    await loadProfiles();
  } catch (e) {
    $("form-error").textContent = String(e);
    $("form-error").classList.remove("hidden");
  }
};

$("btn-cancel").onclick = () => { state.editing = null; showView("panel"); render(); };
$("btn-delete").onclick = async () => {
  const p = state.editing;
  if (!p || !confirm(`Apagar o perfil "${p.name}"?`)) return;
  try {
    await invoke("delete_profile", { id: p.id });
    state.editing = null;
    showView("panel");
    await loadProfiles();
  } catch (e) {
    $("form-error").textContent = String(e);
    $("form-error").classList.remove("hidden");
  }
};
$("btn-new").onclick = () => openEditor(null);
$("btn-empty-new").onclick = () => openEditor(null);
$("btn-edit").onclick = () => { const p = selected(); if (p) openEditor(p); };

// ---------- ambiente ----------
async function checkEnv() {
  const env = await invoke("check_environment");
  const msgs = [];
  if (!env.openfortivpn_version) msgs.push("O <b>openfortivpn</b> não está instalado: <code>sudo apt install openfortivpn</code>");
  if (!env.pkexec_installed) msgs.push("O <b>pkexec</b> não está instalado: <code>sudo apt install pkexec</code>");
  if (!env.helper_installed) msgs.push(`O componente de conexão não foi encontrado em <code>${env.helper_path}</code>. Instale o pacote .deb ou rode <code>sudo ./scripts/instalar-helper.sh</code>.`);
  const box = $("env-warning");
  box.innerHTML = msgs.join("<br><br>");
  box.classList.toggle("hidden", msgs.length === 0);
  if (env.openfortivpn_version) appendLog(`openfortivpn ${env.openfortivpn_version} encontrado.`);
}

// ---------- início ----------
(async () => {
  await listen("vpn-status", (e) => { state.status = e.payload; renderList(); renderStatus(); });
  await listen("vpn-log", (e) => appendLog(e.payload.line, e.payload.level));
  state.status = await invoke("get_status");
  await loadProfiles();
  await checkEnv();
})();
