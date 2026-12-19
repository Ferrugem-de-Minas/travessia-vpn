//! Ciclo de uma conexão: login (SAML, senha ou certificado) -> helper com root (pkexec) -> openfortivpn.

pub mod helper;
pub mod output;
pub mod saml;
pub mod tls;
#[cfg(test)]
mod e2e;

use crate::domain::profile::{AuthKind, LoginMode, Profile};
use crate::domain::status::{State, Status};
use helper::Secrets;
use output::{Event, Parsed};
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

const LOGIN_WINDOW: &str = "saml-login";

/// Quem quer saber das mudanças de estado (bandeja, notificações). Recebe o anterior e o novo.
pub type Observer = Arc<dyn Fn(&AppHandle, &Status, &Status) + Send + Sync>;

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

impl VpnManager {
    pub fn new(observer: Observer) -> Self {
        VpnManager {
            inner: Arc::new(Mutex::new(Inner { status: Status::idle("Desconectado"), cancel: None, stdin: None, user_stop: false })),
            observer,
        }
    }

    pub fn status(&self) -> Status {
        self.inner.lock().unwrap().status.clone()
    }

    fn set(&self, app: &AppHandle, f: impl FnOnce(&mut Status)) {
        let (old, new) = {
            let mut g = self.inner.lock().unwrap();
            let old = g.status.clone();
            f(&mut g.status);
            (old, g.status.clone())
        };
        if old != new {
            let _ = app.emit("vpn-status", new.clone());
            (self.observer)(app, &old, &new);
        }
    }

    fn log(&self, app: &AppHandle, line: &str) {
        let line = mask_secrets(line);
        let _ = app.emit("vpn-log", LogLine { level: level_of(&line), line });
    }

    fn fail(&self, app: &AppHandle, msg: String, digest: Option<String>) {
        self.log(app, &format!("ERRO: {msg}"));
        self.set(app, |s| {
            s.state = State::Error;
            s.message = msg;
            s.ip = None;
            s.iface = None;
            s.dns.clear();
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

    /// Começa a conexão e volta logo; o progresso chega pelos eventos `vpn-status` e `vpn-log`.
    pub fn connect(&self, app: AppHandle, profile: Profile, secrets: Secrets) -> Result<(), String> {
        profile.validate()?;
        {
            let mut g = self.inner.lock().unwrap();
            if !g.status.state.is_free() {
                return Err("Já existe uma conexão em andamento. Desconecte primeiro.".into());
            }
            let (tx, _rx) = watch::channel(false);
            g.cancel = Some(tx);
            g.user_stop = false;
            g.stdin = None;
        }
        let helper = helper::path();
        let problem = if !Path::new(&helper).exists() {
            Some(format!(
                "O componente de conexão não está instalado ({helper}). Instale o pacote .deb do Travessia ou rode: sudo ./scripts/instalar-helper.sh"
            ))
        } else if helper::installed_protocol(&helper) != Some(helper::PROTOCOL) {
            Some(
                "O componente de conexão instalado é de uma versão antiga. Instale o .deb novo ou rode: sudo ./scripts/instalar-helper.sh"
                    .to_string(),
            )
        } else {
            None
        };
        if let Some(msg) = problem {
            self.fail(&app, msg.clone(), None);
            return Err(msg);
        }
        let saml = profile.auth == AuthKind::Saml;
        self.set(&app, |s| {
            *s = Status::idle("");
            s.profile_id = Some(profile.id.clone());
            if saml {
                s.state = State::WaitingLogin;
                s.message = "Faça o login na janela que abriu.".into();
            } else {
                s.state = State::Authorizing;
                s.message = "Confirme sua senha do computador na janela do sistema.".into();
            }
        });
        let me = self.clone();
        tauri::async_runtime::spawn(async move { me.run(app, profile, secrets, helper).await });
        Ok(())
    }

    async fn run(&self, app: AppHandle, profile: Profile, mut secrets: Secrets, helper: String) {
        let Some(cancel_rx) = self.inner.lock().unwrap().cancel.as_ref().map(|tx| tx.subscribe()) else {
            return;
        };

        // 1) No SAML, o login acontece antes e termina num cookie de sessão.
        if profile.auth == AuthKind::Saml {
            let res = match profile.login_mode {
                LoginMode::System => self.login_system_browser(&app, &profile, cancel_rx).await,
                LoginMode::Embedded => self.login_embedded(&app, &profile, cancel_rx).await,
            };
            match res {
                Ok(Some(c)) => secrets.cookie = Some(c),
                Ok(None) => return self.finish_cancelled(&app),
                Err(_) if self.is_cancelled() => return self.finish_cancelled(&app),
                Err((msg, digest)) => return self.fail(&app, msg, digest),
            }
            if self.is_cancelled() {
                return self.finish_cancelled(&app);
            }
            self.set(&app, |s| {
                s.state = State::Authorizing;
                s.message = "Confirme sua senha do computador na janela do sistema.".into();
            });
            self.log(&app, "Login SAML concluído.");
        }

        // 2) Abre o túnel com o helper (o polkit pede a senha do sistema).
        self.log(&app, "Pedindo permissão para abrir o túnel...");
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
                return self.fail(&app, format!("Não consegui chamar o pkexec ({e}). Instale com: sudo apt install pkexec"), None)
            }
        };

        let mut stdin = child.stdin.take().expect("stdin");
        let block = secrets.stdin_block();
        drop(secrets);
        if let Err(e) = stdin.write_all(block.as_bytes()).await {
            return self.fail(&app, format!("Não consegui entregar as credenciais ao helper: {e}"), None);
        }
        drop(block);
        {
            let mut g = self.inner.lock().unwrap();
            if g.user_stop {
                drop(stdin); // pediram para parar enquanto subia: fechar a entrada encerra o helper
            } else {
                g.stdin = Some(stdin);
            }
        }

        let shared = Arc::new(Mutex::new(Parsed::default()));
        let t1 = self.spawn_reader(app.clone(), child.stdout.take().expect("stdout"), shared.clone());
        let t2 = self.spawn_reader(app.clone(), child.stderr.take().expect("stderr"), shared.clone());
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
            return self.set(&app, |s| *s = Status::idle("Desconectado"));
        }
        let msg = match code {
            Some(126) => "A autorização foi cancelada na janela de senha.".to_string(),
            Some(127) => "O sistema não autorizou abrir o túnel. Confira se seu usuário é administrador (grupo sudo) e se o polkit está funcionando.".to_string(),
            _ if parsed.digest.is_some() => "O certificado do gateway não é reconhecido pelo sistema.".to_string(),
            _ if parsed.last_error.is_some() => parsed.last_error.clone().unwrap_or_default(),
            _ if parsed.was_up => "A conexão caiu.".to_string(),
            _ => format!("O túnel terminou (código {}).", code.map(|c| c.to_string()).unwrap_or("?".into())),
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

    fn spawn_reader<R>(&self, app: AppHandle, r: R, parsed: Arc<Mutex<Parsed>>) -> tauri::async_runtime::JoinHandle<()>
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
                if let Some(ev) = ev {
                    me.apply(&app, ev);
                }
            }
        })
    }

    fn apply(&self, app: &AppHandle, ev: Event) {
        match ev {
            Event::Started => self.set(app, |s| {
                if s.state == State::Authorizing {
                    s.state = State::Connecting;
                    s.message = "Abrindo o túnel...".into();
                }
            }),
            Event::Addresses { ip, dns } => self.set(app, |s| {
                s.ip = Some(ip);
                s.dns = dns;
            }),
            Event::Interface(name) => self.set(app, |s| s.iface = Some(name)),
            Event::Up => self.set(app, |s| {
                s.state = State::Connected;
                s.message = "Conectado".into();
                s.since = Some(now_secs());
                s.untrusted_digest = None;
            }),
            Event::Down => self.set(app, |s| {
                if s.state == State::Connected {
                    s.state = State::Reconnecting;
                    s.message = "A conexão caiu. Tentando de novo...".into();
                    s.since = None;
                    s.iface = None;
                }
            }),
        }
    }

    /// Navegador do sistema + servidor local que recebe o id.
    async fn login_system_browser(&self, app: &AppHandle, p: &Profile, cancel: watch::Receiver<bool>) -> LoginResult {
        let listener = saml::bind(p.saml_port).await.map_err(|e| (e, None))?;
        let url = start_url(p, true);
        self.log(app, &format!("Abrindo o navegador em {url}"));
        self.log(app, &format!("Esperando o retorno do login em http://127.0.0.1:{}/ ...", p.saml_port));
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
            Err(tls::ExchangeError::UntrustedCert(d)) => {
                Err((format!("O certificado do gateway não é reconhecido pelo sistema (SHA-256: {d})."), Some(d)))
            }
            Err(tls::ExchangeError::Other(m)) => Err((format!("Falha ao validar o login: {m}"), None)),
        }
    }

    /// Janela do próprio app; lê o cookie SVPNCOOKIE quando o login termina.
    async fn login_embedded(&self, app: &AppHandle, p: &Profile, mut cancel: watch::Receiver<bool>) -> LoginResult {
        let url_s = start_url(p, false);
        let url: tauri::Url = url_s.parse().map_err(|e| (format!("URL inválida: {e}"), None))?;
        let base: tauri::Url =
            format!("https://{}:{}/", p.host, p.port).parse().map_err(|e| (format!("URL inválida: {e}"), None))?;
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
                        return Ok(None); // o usuário fechou a janela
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

    /// Pede para parar: cancela o login ou derruba o túnel.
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
        }
    }

    /// Versão síncrona para a saída do app: fechar a entrada já faz o helper derrubar o túnel.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::profile::sample;

    #[test]
    fn masks_cookie() {
        assert_eq!(mask_secrets("DEBUG:  Cookie: SVPNCOOKIE=abcd==; path=/"), "DEBUG:  Cookie: SVPNCOOKIE=***; path=/");
    }

    #[test]
    fn builds_start_url() {
        let mut p = sample();
        p.realm = "colab".into();
        assert_eq!(start_url(&p, true), "https://vpn.ex.com:10443/remote/saml/start?redirect=1&realm=colab");
        assert_eq!(start_url(&p, false), "https://vpn.ex.com:10443/remote/saml/start?realm=colab");
    }
}
