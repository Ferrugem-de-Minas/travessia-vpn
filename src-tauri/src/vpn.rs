//! Ciclo de uma conexão: login SAML -> cookie -> helper com root (pkexec) -> openfortivpn.

use crate::profiles::{LoginMode, Profile};
use crate::{saml, tls};
use regex::Regex;
use serde::Serialize;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};
use tokio::sync::watch;

pub const DEFAULT_HELPER: &str = "/usr/lib/travessia-vpn/travessia-helper";
const LOGIN_WINDOW: &str = "saml-login";

/// Caminho do helper. Em desenvolvimento dá para apontar outro com TRAVESSIA_HELPER.
pub fn helper_path() -> String {
    std::env::var("TRAVESSIA_HELPER").unwrap_or_else(|_| DEFAULT_HELPER.to_string())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Idle,
    WaitingLogin,
    Exchanging,
    Authorizing,
    Connecting,
    Connected,
    Disconnecting,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub state: State,
    pub message: String,
    pub profile_id: Option<String>,
    pub ip: Option<String>,
    /// Impressão digital de um certificado que o usuário pode decidir confiar.
    pub untrusted_digest: Option<String>,
    pub since: Option<u64>,
}

impl Status {
    fn idle(msg: &str) -> Self {
        Status {
            state: State::Idle,
            message: msg.into(),
            profile_id: None,
            ip: None,
            untrusted_digest: None,
            since: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LogLine {
    pub line: String,
    pub level: &'static str,
}

struct Inner {
    status: Status,
    cancel: Option<watch::Sender<bool>>,
    stdin: Option<ChildStdin>,
    user_stop: bool,
}

#[derive(Clone)]
pub struct VpnManager {
    inner: Arc<Mutex<Inner>>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn mask_secrets(line: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"SVPNCOOKIE=[^;\s]*").unwrap());
    re.replace_all(line, "SVPNCOOKIE=***").into_owned()
}

fn level_of(line: &str) -> &'static str {
    if line.starts_with("ERROR") || line.contains("travessia-helper: não") {
        "error"
    } else if line.starts_with("WARN") {
        "warn"
    } else {
        "info"
    }
}

impl VpnManager {
    pub fn new() -> Self {
        VpnManager {
            inner: Arc::new(Mutex::new(Inner {
                status: Status::idle("Desconectado"),
                cancel: None,
                stdin: None,
                user_stop: false,
            })),
        }
    }

    pub fn status(&self) -> Status {
        self.inner.lock().unwrap().status.clone()
    }

    fn set(&self, app: &AppHandle, f: impl FnOnce(&mut Status)) {
        let st = {
            let mut g = self.inner.lock().unwrap();
            f(&mut g.status);
            g.status.clone()
        };
        let _ = app.emit("vpn-status", st);
    }

    fn log(&self, app: &AppHandle, line: &str) {
        let line = mask_secrets(line);
        let _ = app.emit(
            "vpn-log",
            LogLine {
                level: level_of(&line),
                line,
            },
        );
    }

    fn fail(&self, app: &AppHandle, msg: String, digest: Option<String>) {
        self.log(app, &format!("ERRO: {msg}"));
        self.set(app, |s| {
            s.state = State::Error;
            s.message = msg;
            s.ip = None;
            s.since = None;
            s.untrusted_digest = digest;
        });
        let mut g = self.inner.lock().unwrap();
        g.cancel = None;
        g.stdin = None;
    }

    fn is_cancelled(&self) -> bool {
        self.inner.lock().unwrap().user_stop
    }

    /// Começa a conexão. Volta logo; o progresso chega pelos eventos vpn-status e vpn-log.
    pub fn connect(&self, app: AppHandle, profile: Profile) -> Result<(), String> {
        profile.validate()?;
        {
            let mut g = self.inner.lock().unwrap();
            match g.status.state {
                State::Idle | State::Error => {}
                _ => return Err("Já existe uma conexão em andamento. Desconecte primeiro.".into()),
            }
            let (tx, _rx) = watch::channel(false);
            g.cancel = Some(tx);
            g.user_stop = false;
            g.stdin = None;
        }
        let helper = helper_path();
        if !Path::new(&helper).exists() {
            let msg = format!(
                "O componente de conexão não está instalado ({helper}). Instale o pacote .deb do Travessia ou rode: sudo ./scripts/instalar-helper.sh"
            );
            self.fail(&app, msg.clone(), None);
            return Err(msg);
        }
        self.set(&app, |s| {
            *s = Status::idle("");
            s.state = State::WaitingLogin;
            s.profile_id = Some(profile.id.clone());
            s.message = "Faça o login na janela que abriu.".into();
        });
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            me.run(app, profile, helper).await;
        });
        Ok(())
    }

    async fn run(&self, app: AppHandle, profile: Profile, helper: String) {
        let cancel_rx = match self.inner.lock().unwrap().cancel.as_ref() {
            Some(tx) => tx.subscribe(),
            None => return,
        };

        // 1) Login SAML até ter o cookie de sessão.
        let cookie = match profile.login_mode {
            LoginMode::System => self.login_system_browser(&app, &profile, cancel_rx).await,
            LoginMode::Embedded => self.login_embedded(&app, &profile, cancel_rx).await,
        };
        let cookie = match cookie {
            Ok(Some(c)) => c,
            Ok(None) => {
                self.finish_cancelled(&app);
                return;
            }
            Err((msg, digest)) => {
                if self.is_cancelled() {
                    self.finish_cancelled(&app);
                } else {
                    self.fail(&app, msg, digest);
                }
                return;
            }
        };
        if self.is_cancelled() {
            self.finish_cancelled(&app);
            return;
        }

        // 2) Abre o túnel com o helper (pede a senha do sistema via polkit).
        self.set(&app, |s| {
            s.state = State::Authorizing;
            s.message = "Confirme sua senha na janela do sistema.".into();
        });
        self.log(&app, "Login SAML concluído. Pedindo permissão para abrir o túnel...");

        let mut cmd = Command::new("pkexec");
        cmd.arg(&helper)
            .arg("connect")
            .arg("--host")
            .arg(&profile.host)
            .arg("--port")
            .arg(profile.port.to_string());
        if !profile.realm.is_empty() {
            cmd.arg("--realm").arg(&profile.realm);
        }
        for d in &profile.trusted_certs {
            cmd.arg("--trusted-cert").arg(d);
        }
        if !profile.set_dns {
            cmd.arg("--no-dns");
        }
        if !profile.set_routes {
            cmd.arg("--no-routes");
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(false);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                self.fail(
                    &app,
                    format!("Não consegui chamar o pkexec ({e}). Instale com: sudo apt install pkexec"),
                    None,
                );
                return;
            }
        };

        let mut stdin = child.stdin.take().expect("stdin");
        if let Err(e) = stdin.write_all(format!("{cookie}\n").as_bytes()).await {
            self.fail(&app, format!("Não consegui entregar o cookie ao helper: {e}"), None);
            return;
        }
        drop(cookie);
        {
            let mut g = self.inner.lock().unwrap();
            if g.user_stop {
                // Pediram para parar enquanto o processo subia: fecha a entrada e o helper encerra.
                drop(stdin);
            } else {
                g.stdin = Some(stdin);
            }
        }

        let out = child.stdout.take().expect("stdout");
        let err = child.stderr.take().expect("stderr");
        let shared: Arc<Mutex<Parsed>> = Arc::new(Mutex::new(Parsed::default()));
        let t1 = self.spawn_reader(app.clone(), out, shared.clone());
        let t2 = self.spawn_reader(app.clone(), err, shared.clone());

        let exit = child.wait().await;
        let _ = t1.await;
        let _ = t2.await;
        let code = exit.ok().and_then(|s| s.code());
        let parsed = shared.lock().unwrap().clone();
        let user_stop = {
            let mut g = self.inner.lock().unwrap();
            g.stdin = None;
            g.cancel = None;
            g.user_stop
        };

        if user_stop || (parsed.was_up && code == Some(0)) {
            self.log(&app, "Túnel encerrado.");
            self.set(&app, |s| {
                *s = Status::idle("Desconectado");
            });
            return;
        }

        let msg = match code {
            Some(126) => "A autorização foi cancelada na janela de senha.".to_string(),
            Some(127) => "O sistema não autorizou abrir o túnel. Confira se seu usuário é administrador (grupo sudo) e se o polkit está funcionando.".to_string(),
            _ if parsed.digest.is_some() => "O certificado do gateway não é reconhecido pelo sistema.".to_string(),
            _ if parsed.was_up => "A conexão caiu.".to_string(),
            _ => match &parsed.last_error {
                Some(e) => format!("Não foi possível conectar: {e}"),
                None => format!("O túnel terminou (código {}).", code.map(|c| c.to_string()).unwrap_or("?".into())),
            },
        };
        self.fail(&app, msg, parsed.digest);
    }

    fn finish_cancelled(&self, app: &AppHandle) {
        if let Some(w) = app.get_webview_window(LOGIN_WINDOW) {
            let _ = w.close();
        }
        {
            let mut g = self.inner.lock().unwrap();
            g.cancel = None;
            g.stdin = None;
        }
        self.log(app, "Conexão cancelada.");
        self.set(app, |s| *s = Status::idle("Desconectado"));
    }

    fn spawn_reader<R>(
        &self,
        app: AppHandle,
        r: R,
        parsed: Arc<Mutex<Parsed>>,
    ) -> tauri::async_runtime::JoinHandle<()>
    where
        R: tokio::io::AsyncRead + Unpin + Send + 'static,
    {
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim_end().to_string();
                if line.is_empty() {
                    continue;
                }
                me.log(&app, &line);
                let ev = parsed.lock().unwrap().feed(&line);
                match ev {
                    Some(Event::Started) => me.set(&app, |s| {
                        if s.state == State::Authorizing {
                            s.state = State::Connecting;
                            s.message = "Abrindo o túnel...".into();
                        }
                    }),
                    Some(Event::Up(ip)) => me.set(&app, |s| {
                        s.state = State::Connected;
                        s.message = "Conectado".into();
                        s.ip = ip;
                        s.since = Some(now_secs());
                    }),
                    None => {}
                }
            }
        })
    }

    /// Navegador do sistema + servidor local que recebe o id.
    async fn login_system_browser(
        &self,
        app: &AppHandle,
        p: &Profile,
        cancel: watch::Receiver<bool>,
    ) -> Result<Option<String>, (String, Option<String>)> {
        let listener = saml::bind(p.saml_port).await.map_err(|e| (e, None))?;
        let url = start_url(p, true);
        self.log(app, &format!("Abrindo o navegador em {url}"));
        self.log(
            app,
            &format!("Esperando o retorno do login em http://127.0.0.1:{}/ ...", p.saml_port),
        );
        if let Err(e) = tauri_plugin_opener::open_url(&url, None::<&str>) {
            self.log(app, &format!("Não consegui abrir o navegador ({e}). Abra este endereço manualmente: {url}"));
        }
        let Some(id) = saml::wait_for_id(listener, cancel).await else {
            return Ok(None);
        };
        self.log(app, "Retorno do login recebido. Pegando o cookie de sessão no gateway...");
        self.set(app, |s| {
            s.state = State::Exchanging;
            s.message = "Validando o login com o gateway...".into();
        });
        let (host, port, trusted) = (p.host.clone(), p.port, p.trusted_certs.clone());
        let res = tauri::async_runtime::spawn_blocking(move || tls::exchange_saml_id(&host, port, &id, &trusted))
            .await
            .map_err(|e| (e.to_string(), None))?;
        match res {
            Ok(c) => Ok(Some(c)),
            Err(tls::ExchangeError::UntrustedCert(d)) => Err((
                format!("O certificado do gateway não é reconhecido pelo sistema (SHA-256: {d})."),
                Some(d),
            )),
            Err(tls::ExchangeError::Other(m)) => Err((format!("Falha ao validar o login: {m}"), None)),
        }
    }

    /// Janela do próprio app; lê o cookie SVPNCOOKIE quando o login termina.
    async fn login_embedded(
        &self,
        app: &AppHandle,
        p: &Profile,
        mut cancel: watch::Receiver<bool>,
    ) -> Result<Option<String>, (String, Option<String>)> {
        let url_s = start_url(p, false);
        let url: tauri::Url = url_s.parse().map_err(|e| (format!("URL inválida: {e}"), None))?;
        let base: tauri::Url = format!("https://{}:{}/", p.host, p.port)
            .parse()
            .map_err(|e| (format!("URL inválida: {e}"), None))?;
        if let Some(w) = app.get_webview_window(LOGIN_WINDOW) {
            let _ = w.close();
        }
        self.log(app, &format!("Abrindo a janela de login em {url_s}"));
        let win = WebviewWindowBuilder::new(app, LOGIN_WINDOW, WebviewUrl::External(url))
            .title("Travessia: login da VPN")
            .inner_size(520.0, 720.0)
            .build()
            .map_err(|e| (format!("Não consegui abrir a janela de login: {e}"), None))?;

        let mut tick = tokio::time::interval(Duration::from_millis(700));
        loop {
            tokio::select! {
                _ = cancel.changed() => {
                    if *cancel.borrow() { let _ = win.close(); return Ok(None); }
                }
                _ = tick.tick() => {
                    let Some(w) = app.get_webview_window(LOGIN_WINDOW) else {
                        return Ok(None); // usuário fechou a janela
                    };
                    if let Ok(cookies) = w.cookies_for_url(base.clone()) {
                        if let Some(c) = cookies.iter().find(|c| c.name() == "SVPNCOOKIE" && !c.value().is_empty()) {
                            let v = c.value().to_string();
                            let _ = w.close();
                            self.log(app, "Cookie de sessão recebido pela janela de login.");
                            return Ok(Some(v));
                        }
                    }
                }
            }
        }
    }

    /// Pede para parar (cancela o login ou derruba o túnel).
    pub async fn disconnect(&self, app: &AppHandle) {
        let stdin = {
            let mut g = self.inner.lock().unwrap();
            g.user_stop = true;
            if let Some(tx) = g.cancel.as_ref() {
                let _ = tx.send(true);
            }
            g.stdin.take()
        };
        if let Some(mut s) = stdin {
            self.set(app, |st| {
                st.state = State::Disconnecting;
                st.message = "Desconectando...".into();
            });
            let _ = s.write_all(b"stop\n").await;
            let _ = s.flush().await;
            drop(s);
        }
    }

    /// Versão síncrona para a saída do app: fechar a entrada já basta para o helper derrubar o túnel.
    pub fn shutdown_blocking(&self) {
        let mut g = self.inner.lock().unwrap();
        g.user_stop = true;
        if let Some(tx) = g.cancel.as_ref() {
            let _ = tx.send(true);
        }
        g.stdin = None;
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

#[derive(Default, Clone)]
struct Parsed {
    started: bool,
    was_up: bool,
    ip: Option<String>,
    digest: Option<String>,
    last_error: Option<String>,
}

enum Event {
    Started,
    Up(Option<String>),
}

impl Parsed {
    fn feed(&mut self, line: &str) -> Option<Event> {
        static RE_IP: OnceLock<Regex> = OnceLock::new();
        static RE_CERT: OnceLock<Regex> = OnceLock::new();
        let re_ip = RE_IP.get_or_init(|| Regex::new(r"Got addresses: \[([0-9.]+)\]").unwrap());
        let re_cert = RE_CERT.get_or_init(|| Regex::new(r"trusted-cert[ =]+([0-9a-f]{64})").unwrap());

        if let Some(c) = re_ip.captures(line) {
            self.ip = Some(c[1].to_string());
        }
        if let Some(c) = re_cert.captures(line) {
            self.digest = Some(c[1].to_string());
        }
        if let Some(rest) = line.strip_prefix("ERROR:") {
            let rest = rest.trim();
            if !rest.starts_with("--trusted-cert") && !rest.starts_with("trusted-cert") && !rest.is_empty() {
                self.last_error = Some(rest.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("travessia-helper: ") {
            if rest.starts_with("não") || rest.contains("inválid") || rest.contains("precisa") {
                self.last_error = Some(rest.to_string());
            }
        }
        if line.contains("Tunnel is up and running") {
            self.was_up = true;
            return Some(Event::Up(self.ip.clone()));
        }
        if !self.started && (line.starts_with("INFO:") || line.starts_with("WARN:") || line.starts_with("ERROR:")) {
            self.started = true;
            return Some(Event::Started);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_cookie() {
        assert_eq!(
            mask_secrets("DEBUG:  Cookie: SVPNCOOKIE=abcd==; path=/"),
            "DEBUG:  Cookie: SVPNCOOKIE=***; path=/"
        );
    }

    #[test]
    fn parses_openfortivpn_output() {
        let mut p = Parsed::default();
        assert!(matches!(p.feed("INFO:   Connected to gateway."), Some(Event::Started)));
        p.feed("INFO:   Got addresses: [10.212.134.200], ns [10.0.0.53, 0.0.0.0]");
        match p.feed("INFO:   Tunnel is up and running.") {
            Some(Event::Up(Some(ip))) => assert_eq!(ip, "10.212.134.200"),
            _ => panic!("esperava Up"),
        }
        let d = "a".repeat(64);
        p.feed(&format!("ERROR:      --trusted-cert {d}"));
        assert_eq!(p.digest.as_deref(), Some(d.as_str()));
    }

    #[test]
    fn builds_start_url() {
        let p = Profile {
            id: "x".into(),
            name: "n".into(),
            host: "vpn.ex.com".into(),
            port: 10443,
            realm: "colab".into(),
            saml_port: 8020,
            trusted_certs: vec![],
            login_mode: LoginMode::System,
            set_dns: true,
            set_routes: true,
        };
        assert_eq!(start_url(&p, true), "https://vpn.ex.com:10443/remote/saml/start?redirect=1&realm=colab");
        assert_eq!(start_url(&p, false), "https://vpn.ex.com:10443/remote/saml/start?realm=colab");
    }
}
