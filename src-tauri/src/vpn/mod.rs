//! Ciclo das conexões (uma do computador inteiro e quantas isoladas quiser): login (SAML, senha ou certificado) -> helper com root (pkexec) -> openfortivpn.

pub mod diagnose;
pub mod helper;
pub mod launch;
pub mod output;
pub mod saml;
pub mod space;
pub mod tls;
#[cfg(test)]
mod e2e;

use crate::domain::profile::{AuthKind, LoginMode, Profile};
use crate::domain::status::{State, Status};
use helper::Secrets;
use output::{Event, Parsed};
use crate::infra::traffic::Traffic;
use regex::Regex;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, watch};

fn login_window(p: &Profile) -> String {
    format!("saml-login-{}", p.space_id())
}

/// Quem quer saber das mudanças de estado (bandeja, notificações). Recebe o anterior e o novo.
pub type Observer = Arc<dyn Fn(&AppHandle, &Status, &Status) + Send + Sync>;

#[derive(Debug, Clone, Serialize)]
pub struct LogLine {
    pub line: String,
    pub level: &'static str,
    pub profile_id: String,
}

/// A conexão de um perfil. Fica guardada depois de terminar, para mostrar o último erro.
struct Session {
    status: Status,
    cancel: Option<watch::Sender<bool>>,
    /// Linhas para a entrada do helper. Soltar este lado fecha a entrada, e o helper encerra o túnel.
    control: Option<mpsc::UnboundedSender<String>>,
    user_stop: bool,
    /// Bytes contados pelo helper (só no espaço isolado, que o app não enxerga).
    traffic: Option<Traffic>,
}

type Sessions = BTreeMap<String, Session>;

#[derive(Clone)]
pub struct VpnManager {
    sessions: Arc<Mutex<Sessions>>,
    observer: Observer,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn mask_secrets(line: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"SVPNCOOKIE=[^;\s]*").unwrap());
    re.replace_all(line, "SVPNCOOKIE=***").into_owned()
}

fn level_of(line: &str) -> &'static str {
    if line.starts_with("ERROR") || line.starts_with("ERRO") || line.contains("travessia-helper: não") {
        "error"
    } else if line.starts_with("WARN") {
        "warn"
    } else {
        "info"
    }
}

type LoginResult = Result<Option<String>, (String, Option<String>)>;

fn disconnected(id: &str) -> Status {
    Status::of(id, crate::i18n::tr("Desconectado", "Disconnected"))
}

impl Session {
    fn release(&mut self) {
        self.cancel = None;
        self.control = None;
        self.traffic = None;
    }
}

/// A única que muda a rede do computador inteiro, se houver: só pode existir uma.
fn whole_computer_busy(sessions: &Sessions, except: &str) -> bool {
    sessions.iter().any(|(id, s)| id != except && !s.status.isolated && !s.status.state.is_free())
}

impl VpnManager {
    pub fn new(observer: Observer) -> Self {
        VpnManager { sessions: Arc::default(), observer }
    }

    /// Estado de um perfil (desconectado, se ele nunca conectou).
    pub fn status(&self, id: &str) -> Status {
        self.sessions.lock().unwrap().get(id).map(|s| s.status.clone()).unwrap_or_else(|| disconnected(id))
    }

    /// Todas as conexões que não estão paradas, mais as que terminaram em erro.
    pub fn statuses(&self) -> Vec<Status> {
        self.sessions.lock().unwrap().values().map(|s| s.status.clone()).filter(|s| s.state != State::Idle).collect()
    }

    pub fn traffic(&self, id: &str) -> Option<Traffic> {
        let g = self.sessions.lock().unwrap();
        let s = g.get(id)?;
        if s.status.isolated {
            s.traffic
        } else {
            crate::infra::traffic::read(s.status.iface.as_deref()?)
        }
    }

    /// Esquece um perfil apagado.
    pub fn forget(&self, id: &str) {
        self.sessions.lock().unwrap().remove(id);
    }

    fn with<T>(&self, id: &str, f: impl FnOnce(&mut Session) -> T) -> Option<T> {
        self.sessions.lock().unwrap().get_mut(id).map(f)
    }

    fn set(&self, app: &AppHandle, id: &str, f: impl FnOnce(&mut Status)) {
        let Some((old, new)) = self.with(id, |s| {
            let old = s.status.clone();
            f(&mut s.status);
            (old, s.status.clone())
        }) else {
            return;
        };
        if old != new {
            let _ = app.emit("vpn-status", new.clone());
            (self.observer)(app, &old, &new);
        }
    }

    fn log(&self, app: &AppHandle, id: &str, line: &str) {
        let line = mask_secrets(line);
        let _ = app.emit("vpn-log", LogLine { level: level_of(&line), line, profile_id: id.into() });
    }

    fn fail(&self, app: &AppHandle, id: &str, msg: String, digest: Option<String>) {
        self.log(app, id, &format!("ERRO: {msg}"));
        self.with(id, Session::release);
        self.set(app, id, |s| {
            s.state = State::Error;
            s.message = msg;
            s.ip = None;
            s.iface = None;
            s.dns.clear();
            s.since = None;
            s.expires_at = None;
            s.untrusted_digest = digest;
        });
    }

    fn is_cancelled(&self, id: &str) -> bool {
        self.with(id, |s| s.user_stop).unwrap_or(true)
    }

    /// Manda uma linha para o helper de uma conexão ativa.
    fn send(&self, id: &str, line: String) -> bool {
        self.with(id, |s| s.status.state == State::Connected && s.control.as_ref().is_some_and(|c| c.send(line).is_ok())).unwrap_or(false)
    }

    /// Abre um programa no espaço isolado e confere se ele ficou mesmo lá dentro.
    pub async fn open(&self, app: &AppHandle, p: &Profile, target: launch::Target) -> Result<(), String> {
        if !self.status(&p.id).isolated {
            return Err(crate::i18n::tr("Esta conexão vale para o computador inteiro: abra o programa normalmente.", "This connection covers the whole computer: open the app as usual.").into());
        }
        let space = p.space_id();
        let argv = {
            let space = space.clone();
            tauri::async_runtime::spawn_blocking(move || launch::command(&target, &space)).await.map_err(|e| e.to_string())??
        };
        let before = space::pids(&space);
        if !self.send(&p.id, launch::control_line(&argv, &p.name, &[])) {
            return Err(crate::i18n::tr("Conecte esta VPN antes de abrir um programa nela.", "Connect this VPN before opening an app in it.").into());
        }
        self.log(app, &p.id, &crate::trf!("Abrindo no espaço isolado: {}", "Opening in the isolated space: {}", argv.join(" ")));
        // Um programa que só avisou a janela já aberta lá fora termina antes disto.
        tokio::time::sleep(Duration::from_millis(2500)).await;
        if space::pids(&space).difference(&before).next().is_none() {
            return Err(crate::i18n::tr(
                "O programa não ficou aberto dentro da VPN. Se ele já estava aberto fora dela, feche-o e tente de novo.",
                "The app didn't stay open inside the VPN. If it was already open outside, close it and try again.",
            )
            .into());
        }
        Ok(())
    }

    /// Procura o problema de uma conexão ativa, de dentro do espaço dela quando é isolada.
    pub async fn diagnose(&self, p: &Profile, target: &str) -> Result<Vec<diagnose::Step>, String> {
        let st = self.status(&p.id);
        let (State::Connected, Some(iface)) = (st.state, st.iface) else {
            return Err(crate::i18n::tr("Conecte a VPN antes de diagnosticar.", "Connect the VPN before running the diagnosis.").into());
        };
        let (host, port) = diagnose::parse_target(target)?;
        // No espaço isolado, o DNS da VPN vale para tudo: não há o que dividir.
        let split_dns = p.split_dns && !p.isolated;
        let request = diagnose::Request { iface, dns: st.dns, host, port, set_dns: p.set_dns, split_dns, set_routes: p.set_routes };
        if !st.isolated {
            return tauri::async_runtime::spawn_blocking(move || diagnose::run(&request)).await.map_err(|e| e.to_string());
        }
        let failed = |e: String| crate::trf!("Não consegui rodar o diagnóstico: {e}", "Couldn't run the diagnosis: {e}");
        let exe = std::env::current_exe().map_err(|e| failed(e.to_string()))?;
        let dir = std::env::var("XDG_RUNTIME_DIR").map_err(|_| failed("XDG_RUNTIME_DIR".into()))?;
        let file = format!("{dir}/travessia-diagnose-{}.json", uuid::Uuid::new_v4());
        let argv = [exe.display().to_string(), "diagnose".into(), helper::encode(&serde_json::to_vec(&request).unwrap_or_default()), file.clone()];
        // O AppImage traz as próprias bibliotecas, e este programa é ele mesmo.
        let libs: Vec<String> = std::env::var("LD_LIBRARY_PATH").ok().map(|v| format!("LD_LIBRARY_PATH={v}")).into_iter().collect();
        if !self.send(&p.id, launch::control_line(&argv, &p.name, &libs)) {
            return Err(failed("helper".into()));
        }
        for _ in 0..120 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Ok(data) = std::fs::read(&file) {
                let _ = std::fs::remove_file(&file);
                return serde_json::from_slice(&data).map_err(|e| failed(e.to_string()));
            }
        }
        Err(failed(crate::i18n::tr("demorou demais", "it took too long").into()))
    }

    /// Começa a conexão e volta logo; o progresso chega pelos eventos `vpn-status` e `vpn-log`.
    pub fn connect(&self, app: AppHandle, profile: Profile, secrets: Secrets) -> Result<(), String> {
        profile.validate()?;
        let id = profile.id.clone();
        {
            let mut g = self.sessions.lock().unwrap();
            if g.get(&id).is_some_and(|s| !s.status.state.is_free()) {
                return Err(crate::i18n::tr("Este perfil já está conectado ou conectando.", "This profile is already connected or connecting.").into());
            }
            if !profile.isolated && whole_computer_busy(&g, &id) {
                return Err(crate::i18n::tr(
                    "Outra VPN já está valendo para o computador inteiro. Desconecte-a, ou use o espaço isolado em um dos perfis para ter as duas.",
                    "Another VPN already covers the whole computer. Disconnect it, or use the isolated space in one of the profiles to have both.",
                )
                .into());
            }
            let (tx, _rx) = watch::channel(false);
            // O estado já reserva a vaga: outro pedido ao mesmo tempo é recusado.
            let status = Status { state: State::Connecting, isolated: profile.isolated, ..Status::of(&id, "") };
            g.insert(id.clone(), Session { status, cancel: Some(tx), control: None, user_stop: false, traffic: None });
        }
        let helper = helper::path();
        let problem = if !Path::new(&helper).exists() {
            Some(crate::trf!(
                "O componente de conexão não está instalado ({helper}). Instale o pacote .deb do Travessia ou rode: sudo ./scripts/instalar-helper.sh", "The connection component is not installed ({helper}). Install the Travessia .deb package or run: sudo ./scripts/instalar-helper.sh"
            ))
        } else if helper::installed_protocol(&helper) != Some(helper::PROTOCOL) {
            Some(
                crate::i18n::tr("O componente de conexão instalado é de uma versão antiga. Instale o .deb novo ou rode: sudo ./scripts/instalar-helper.sh", "The installed connection component is from an old version. Install the new .deb or run: sudo ./scripts/instalar-helper.sh")
                    .to_string(),
            )
        } else {
            None
        };
        if let Some(msg) = problem {
            self.fail(&app, &id, msg.clone(), None);
            return Err(msg);
        }
        let saml = profile.auth == AuthKind::Saml;
        self.set(&app, &id, |s| {
            if saml {
                s.state = State::WaitingLogin;
                s.message = crate::i18n::tr("Faça o login na janela que abriu.", "Log in using the window that opened.").into();
            } else {
                s.state = State::Authorizing;
                s.message = crate::i18n::tr("Confirme sua senha do computador na janela do sistema.", "Confirm your computer password in the system window.").into();
            }
        });
        let me = self.clone();
        tauri::async_runtime::spawn(async move { me.run(app, profile, secrets, helper).await });
        Ok(())
    }

    async fn run(&self, app: AppHandle, profile: Profile, mut secrets: Secrets, helper: String) {
        let Some(cancel_rx) = self.with(&profile.id, |s| s.cancel.as_ref().map(|tx| tx.subscribe())).flatten() else {
            return;
        };
        let id = profile.id.clone();
        let id = id.as_str();

        // 1) No SAML, o login acontece antes e termina num cookie de sessão.
        if profile.auth == AuthKind::Saml {
            let res = match profile.login_mode {
                LoginMode::System => self.login_system_browser(&app, &profile, cancel_rx).await,
                LoginMode::Embedded => self.login_embedded(&app, &profile, cancel_rx).await,
            };
            match res {
                Ok(Some(c)) => secrets.cookie = Some(c),
                Ok(None) => return self.finish_cancelled(&app, &profile),
                Err(_) if self.is_cancelled(id) => return self.finish_cancelled(&app, &profile),
                Err((msg, digest)) => return self.fail(&app, id, msg, digest),
            }
            if self.is_cancelled(id) {
                return self.finish_cancelled(&app, &profile);
            }
            self.set(&app, id, |s| {
                s.state = State::Authorizing;
                s.message = crate::i18n::tr("Confirme sua senha do computador na janela do sistema.", "Confirm your computer password in the system window.").into();
            });
            self.log(&app, id, crate::i18n::tr("Login SAML concluído.", "SAML login complete."));
        }

        // 2) Abre o túnel com o helper (o polkit pede a senha do sistema).
        self.log(&app, id, crate::i18n::tr("Pedindo permissão para abrir o túnel...", "Asking for permission to open the tunnel..."));
        let mut cmd = Command::new("pkexec");
        cmd.arg(&helper)
            .args(helper::args(&profile))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(false);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                return self.fail(&app, id, crate::trf!("Não consegui chamar o pkexec ({e}). Instale com: sudo apt install pkexec", "Couldn't run pkexec ({e}). Install it with: sudo apt install pkexec"), None)
            }
        };

        let mut stdin = child.stdin.take().expect("stdin");
        let block = secrets.stdin_block();
        drop(secrets);
        if let Err(e) = stdin.write_all(block.as_bytes()).await {
            return self.fail(&app, id, crate::trf!("Não consegui entregar as credenciais ao helper: {e}", "Couldn't pass the credentials to the helper: {e}"), None);
        }
        drop(block);
        let (tx, mut lines) = mpsc::unbounded_channel::<String>();
        // Se pediram para parar enquanto subia, `tx` cai aqui, a entrada fecha e o helper encerra.
        self.with(id, |s| {
            if !s.user_stop {
                s.control = Some(tx);
            }
        });
        tauri::async_runtime::spawn(async move {
            while let Some(line) = lines.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                    break;
                }
            }
        });

        let shared = Arc::new(Mutex::new(Parsed::default()));
        let t1 = self.spawn_reader(app.clone(), &profile, child.stdout.take().expect("stdout"), shared.clone());
        let t2 = self.spawn_reader(app.clone(), &profile, child.stderr.take().expect("stderr"), shared.clone());
        let exit = child.wait().await;
        let _ = t1.await;
        let _ = t2.await;
        let code = exit.ok().and_then(|s| s.code());
        let parsed = shared.lock().unwrap().clone();
        let user_stop = self
            .with(id, |s| {
                s.release();
                s.user_stop
            })
            .unwrap_or(true);

        if user_stop || (parsed.was_up && code == Some(0)) {
            self.log(&app, id, crate::i18n::tr("Túnel encerrado.", "Tunnel closed."));
            return self.set(&app, id, |s| *s = disconnected(id));
        }
        let msg = match code {
            Some(126) => crate::i18n::tr("A autorização foi cancelada na janela de senha.", "Authorization was canceled in the password window.").to_string(),
            Some(127) => crate::i18n::tr("O sistema não autorizou abrir o túnel. Confira se seu usuário é administrador (grupo sudo) e se o polkit está funcionando.", "The system didn't authorize opening the tunnel. Check that your user is an administrator (sudo group) and that polkit is working.").to_string(),
            _ if parsed.digest.is_some() => crate::i18n::tr("O certificado do gateway não é reconhecido pelo sistema.", "The system doesn't recognize the gateway certificate.").to_string(),
            _ if parsed.last_error.is_some() => parsed.last_error.clone().unwrap_or_default(),
            _ if parsed.was_up => crate::i18n::tr("A conexão caiu.", "The connection dropped.").to_string(),
            _ => crate::trf!("O túnel terminou (código {}).", "The tunnel ended (code {}).", code.map(|c| c.to_string()).unwrap_or("?".into())),
        };
        self.fail(&app, id, msg, parsed.digest);
    }

    fn finish_cancelled(&self, app: &AppHandle, p: &Profile) {
        let id = p.id.as_str();
        if let Some(w) = app.get_webview_window(&login_window(p)) {
            let _ = w.close();
        }
        self.with(id, Session::release);
        self.log(app, id, crate::i18n::tr("Conexão cancelada.", "Connection canceled."));
        self.set(app, id, |s| *s = disconnected(id));
    }

    fn spawn_reader<R>(&self, app: AppHandle, p: &Profile, r: R, parsed: Arc<Mutex<Parsed>>) -> tauri::async_runtime::JoinHandle<()>
    where
        R: tokio::io::AsyncRead + Unpin + Send + 'static,
    {
        let me = self.clone();
        let p = p.clone();
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim_end().to_string();
                if line.is_empty() {
                    continue;
                }
                if let Some(t) = output::stats(&line) {
                    me.with(&p.id, |s| s.traffic = Some(t));
                    continue;
                }
                me.log(&app, &p.id, &line);
                let ev = parsed.lock().unwrap().feed(&line);
                if let Some(ev) = ev {
                    me.apply(&app, &p, ev);
                }
            }
        })
    }

    fn apply(&self, app: &AppHandle, p: &Profile, ev: Event) {
        let id = p.id.as_str();
        match ev {
            Event::Started => self.set(app, id, |s| {
                if s.state == State::Authorizing {
                    s.state = State::Connecting;
                    s.message = crate::i18n::tr("Abrindo o túnel...", "Opening the tunnel...").into();
                }
            }),
            Event::Addresses { ip, dns } => self.set(app, id, |s| {
                s.ip = Some(ip);
                s.dns = dns;
            }),
            Event::Interface(name) => self.set(app, id, |s| s.iface = Some(name)),
            Event::Up => self.set(app, id, |s| {
                s.state = State::Connected;
                s.message = crate::i18n::tr("Conectado", "Connected").into();
                s.since = Some(now_secs());
                // Com senha, reconectar abre uma sessão nova; no SAML, o cookie é o mesmo do começo.
                if p.session_hours > 0 && (s.expires_at.is_none() || p.auth != AuthKind::Saml) {
                    s.expires_at = Some(now_secs() + u64::from(p.session_hours) * 3600);
                }
                s.untrusted_digest = None;
            }),
            Event::Down => self.set(app, id, |s| {
                if s.state == State::Connected {
                    s.state = State::Reconnecting;
                    s.message = crate::i18n::tr("A conexão caiu. Tentando de novo...", "The connection dropped. Trying again...").into();
                    s.since = None;
                    s.iface = None;
                }
            }),
        }
    }

    /// Navegador do sistema + servidor local que recebe o id.
    async fn login_system_browser(&self, app: &AppHandle, p: &Profile, cancel: watch::Receiver<bool>) -> LoginResult {
        let id = p.id.as_str();
        let listener = saml::bind(p.saml_port).await.map_err(|e| (e, None))?;
        let url = start_url(p, true);
        self.log(app, id, &crate::trf!("Abrindo o navegador em {url}", "Opening the browser at {url}"));
        self.log(app, id, &crate::trf!("Esperando o retorno do login em http://127.0.0.1:{}/ ...", "Waiting for the login callback at http://127.0.0.1:{}/ ...", p.saml_port));
        if let Err(e) = tauri_plugin_opener::open_url(&url, None::<&str>) {
            self.log(app, id, &crate::trf!("Não consegui abrir o navegador ({e}). Abra este endereço manualmente: {url}", "Couldn't open the browser ({e}). Open this address manually: {url}"));
        }
        let Some(saml_id) = saml::wait_for_id(listener, cancel).await else {
            return Ok(None);
        };
        self.log(app, id, crate::i18n::tr("Retorno do login recebido. Pegando o cookie de sessão no gateway...", "Login callback received. Getting the session cookie from the gateway..."));
        self.set(app, id, |s| {
            s.state = State::Exchanging;
            s.message = crate::i18n::tr("Validando o login com o gateway...", "Validating the login with the gateway...").into();
        });
        let (host, port, trusted) = (p.host.clone(), p.port, p.trusted_certs.clone());
        let res = tauri::async_runtime::spawn_blocking(move || tls::exchange_saml_id(&host, port, &saml_id, &trusted))
            .await
            .map_err(|e| (e.to_string(), None))?;
        match res {
            Ok(c) => Ok(Some(c)),
            Err(tls::ExchangeError::UntrustedCert(d)) => {
                Err((crate::trf!("O certificado do gateway não é reconhecido pelo sistema (SHA-256: {d}).", "The system doesn't recognize the gateway certificate (SHA-256: {d})."), Some(d)))
            }
            Err(tls::ExchangeError::Other(m)) => Err((crate::trf!("Falha ao validar o login: {m}", "Couldn't validate the login: {m}"), None)),
        }
    }

    /// Janela do próprio app; lê o cookie SVPNCOOKIE quando o login termina.
    async fn login_embedded(&self, app: &AppHandle, p: &Profile, mut cancel: watch::Receiver<bool>) -> LoginResult {
        let id = p.id.as_str();
        let window = login_window(p);
        let url_s = start_url(p, false);
        let url: tauri::Url = url_s.parse().map_err(|e| (crate::trf!("URL inválida: {e}", "Invalid URL: {e}"), None))?;
        let base: tauri::Url =
            format!("https://{}:{}/", p.host, p.port).parse().map_err(|e| (crate::trf!("URL inválida: {e}", "Invalid URL: {e}"), None))?;
        if let Some(w) = app.get_webview_window(&window) {
            let _ = w.close();
        }
        self.log(app, id, &crate::trf!("Abrindo a janela de login em {url_s}", "Opening the login window at {url_s}"));
        let win = WebviewWindowBuilder::new(app, &window, WebviewUrl::External(url))
            .title(crate::i18n::tr("Travessia: login da VPN", "Travessia: VPN login"))
            .inner_size(520.0, 720.0)
            .build()
            .map_err(|e| (crate::trf!("Não consegui abrir a janela de login: {e}", "Couldn't open the login window: {e}"), None))?;

        let mut tick = tokio::time::interval(Duration::from_millis(700));
        loop {
            tokio::select! {
                _ = cancel.changed() => {
                    if *cancel.borrow() { let _ = win.close(); return Ok(None); }
                }
                _ = tick.tick() => {
                    let Some(w) = app.get_webview_window(&window) else {
                        return Ok(None); // o usuário fechou a janela
                    };
                    if let Ok(cookies) = w.cookies_for_url(base.clone()) {
                        if let Some(c) = cookies.iter().find(|c| c.name() == "SVPNCOOKIE" && !c.value().is_empty()) {
                            let v = c.value().to_string();
                            let _ = w.close();
                            self.log(app, id, crate::i18n::tr("Cookie de sessão recebido pela janela de login.", "Session cookie received from the login window."));
                            return Ok(Some(v));
                        }
                    }
                }
            }
        }
    }

    /// Pede para parar: cancela o login ou derruba o túnel do perfil.
    pub fn disconnect(&self, app: &AppHandle, id: &str) {
        let control = self.with(id, |s| {
            s.user_stop = true;
            if let Some(tx) = s.cancel.as_ref() {
                let _ = tx.send(true);
            }
            s.control.take()
        });
        if let Some(Some(c)) = control {
            self.set(app, id, |st| {
                st.state = State::Disconnecting;
                st.message = crate::i18n::tr("Desconectando...", "Disconnecting...").into();
            });
            let _ = c.send("stop\n".into());
        }
    }

    /// Para a saída do app: com o processo, fecham as entradas, e cada helper derruba o seu túnel.
    pub fn shutdown_blocking(&self) {
        for s in self.sessions.lock().unwrap().values_mut() {
            s.user_stop = true;
            if let Some(tx) = s.cancel.as_ref() {
                let _ = tx.send(true);
            }
            s.control = None;
        }
    }
}

fn start_url(p: &Profile, redirect: bool) -> String {
    let mut u = format!("https://{}:{}/remote/saml/start", p.host, p.port);
    let mut q: Vec<String> = Vec::new();
    if redirect {
        q.push("redirect=1".into());
    }
    if !p.realm.is_empty() {
        q.push(format!("realm={}", url::form_urlencoded::byte_serialize(p.realm.as_bytes()).collect::<String>()));
    }
    if !q.is_empty() {
        u.push('?');
        u.push_str(&q.join("&"));
    }
    u
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::profile::sample;

    #[test]
    fn masks_cookie() {
        assert_eq!(mask_secrets("DEBUG:  Cookie: SVPNCOOKIE=abcd==; path=/"), "DEBUG:  Cookie: SVPNCOOKIE=***; path=/");
    }

    #[test]
    fn only_one_vpn_covers_the_whole_computer() {
        let session = |isolated, state| Session {
            status: Status { state, isolated, ..Status::idle("") },
            cancel: None,
            control: None,
            user_stop: false,
            traffic: None,
        };
        let mut g = Sessions::new();
        g.insert("a".into(), session(true, State::Connected));
        assert!(!whole_computer_busy(&g, "x"), "isolada não ocupa o computador");
        g.insert("b".into(), session(false, State::Error));
        assert!(!whole_computer_busy(&g, "x"));
        g.insert("b".into(), session(false, State::Connecting));
        assert!(whole_computer_busy(&g, "x"));
        assert!(!whole_computer_busy(&g, "b"));
    }

    #[test]
    fn builds_start_url() {
        let mut p = sample();
        p.realm = "colab".into();
        assert_eq!(start_url(&p, true), "https://vpn.ex.com:10443/remote/saml/start?redirect=1&realm=colab");
        assert_eq!(start_url(&p, false), "https://vpn.ex.com:10443/remote/saml/start?realm=colab");
    }
}
