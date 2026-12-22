//! Descobre por que algo não abre pela VPN e diz em palavras simples, com o conserto quando há um.
//!
//! Roda num processo à parte (`travessia-vpn diagnose`), porque no espaço isolado as perguntas têm
//! de sair de dentro dele.

use crate::i18n::tr;
use crate::trf;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub iface: String,
    pub dns: Vec<String>,
    pub host: Option<String>,
    pub port: u16,
    pub set_dns: bool,
    pub split_dns: bool,
    pub set_routes: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Warn,
    Fail,
}

/// Mudança no perfil que resolve o problema (vale na próxima conexão).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Fix {
    UseVpnDns,
    UseVpnRoutes,
    AddDomain { domain: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub level: Level,
    pub text: String,
    #[serde(default)]
    pub fix: Option<Fix>,
}

fn step(level: Level, text: impl Into<String>) -> Step {
    Step { level, text: text.into(), fix: None }
}

/// Resposta de um servidor DNS: não respondeu, ou os endereços (nenhum = o nome não existe lá).
type Answer = Option<Vec<Ipv4Addr>>;

pub fn query(host: &str) -> Vec<u8> {
    let mut q = vec![0x54, 0x56, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in host.trim_end_matches('.').split('.').filter(|l| !l.is_empty() && l.len() < 64) {
        q.push(label.len() as u8);
        q.extend(label.as_bytes());
    }
    q.extend([0, 0, 1, 0, 1]);
    q
}

fn skip_name(p: &[u8], mut i: usize) -> Option<usize> {
    loop {
        match *p.get(i)? {
            0 => return Some(i + 1),
            n if n & 0xC0 == 0xC0 => return Some(i + 2),
            n => i += n as usize + 1,
        }
    }
}

pub fn parse_reply(p: &[u8]) -> Option<Vec<Ipv4Addr>> {
    if p.len() < 12 || p[..2] != [0x54, 0x56] || p[2] & 0x80 == 0 {
        return None;
    }
    let count = |i: usize| u16::from_be_bytes([p[i], p[i + 1]]);
    let (questions, answers) = (count(4), count(6));
    let mut i = 12;
    for _ in 0..questions {
        i = skip_name(p, i)? + 4;
    }
    let mut out = Vec::new();
    for _ in 0..answers {
        i = skip_name(p, i)?;
        let head = p.get(i..i + 10)?;
        let size = u16::from_be_bytes([head[8], head[9]]) as usize;
        let data = p.get(i + 10..i + 10 + size)?;
        if head[..2] == [0, 1] && size == 4 {
            out.push(Ipv4Addr::new(data[0], data[1], data[2], data[3]));
        }
        i += 10 + size;
    }
    Some(out)
}

fn ask(server: &str, host: &str) -> Answer {
    let addr: IpAddr = server.parse().ok()?;
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect((addr, 53)).ok()?;
    let mut buf = [0u8; 1500];
    for _ in 0..2 {
        sock.send(&query(host)).ok()?;
        sock.set_read_timeout(Some(Duration::from_millis(1500))).ok()?;
        if let Ok(n) = sock.recv(&mut buf) {
            return parse_reply(&buf[..n]);
        }
    }
    None
}

/// O que o sistema responde para o nome. O resolvedor não tem limite de tempo, daí a thread.
fn system_lookup(host: &str) -> Vec<IpAddr> {
    let (tx, rx) = std::sync::mpsc::channel();
    let name = host.to_string();
    std::thread::spawn(move || tx.send((name.as_str(), 0u16).to_socket_addrs().map(|a| a.map(|s| s.ip()).collect::<Vec<_>>()).unwrap_or_default()));
    rx.recv_timeout(Duration::from_secs(8)).unwrap_or_default()
}

/// Interface por onde o sistema mandaria um pacote para o endereço.
fn route_device(ip: IpAddr) -> Option<String> {
    let out = std::process::Command::new("ip").args(["-o", "route", "get", &ip.to_string()]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut words = text.split_whitespace();
    words.find(|w| *w == "dev")?;
    words.next().map(String::from)
}

fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || (v.octets()[0] == 100 && (64..128).contains(&v.octets()[1])),
        IpAddr::V6(v) => (v.segments()[0] & 0xfe00) == 0xfc00,
    }
}

/// Domínio a mandar para a VPN: `jira.corp.empresa.com` vira `corp.empresa.com`.
pub fn parent_domain(host: &str) -> Option<String> {
    let host = host.trim_end_matches('.');
    if host.parse::<IpAddr>().is_ok() {
        return None;
    }
    let (_, rest) = host.split_once('.')?;
    // "empresa.com" sozinho: o domínio é ele mesmo, não o "com" inteiro.
    Some(if rest.contains('.') || rest == "local" || rest == "lan" { rest } else { host }.to_lowercase())
}

/// Compara o que o DNS da VPN e o computador responderam. Sem rede: dá para testar.
pub fn judge_name(r: &Request, host: &str, vpn: &Answer, system: &[IpAddr]) -> Step {
    let vpn_ips: Vec<IpAddr> = vpn.iter().flatten().map(|v| IpAddr::V4(*v)).collect();
    let matches = system.iter().any(|ip| vpn_ips.contains(ip));
    if !system.is_empty() && (vpn_ips.is_empty() || matches) {
        return step(Level::Ok, trf!("O nome {host} é encontrado ({}).", "The name {host} is found ({}).", system[0]));
    }
    // O computador não acha o nome, ou acha outro endereço (o de fora) no lugar do interno.
    if !vpn_ips.is_empty() {
        let fix = if !r.set_dns {
            Some(Fix::UseVpnDns)
        } else if r.split_dns {
            parent_domain(host).map(|domain| Fix::AddDomain { domain })
        } else {
            None
        };
        let internal = is_private(vpn_ips[0]) && !system.iter().any(|ip| is_private(*ip));
        let level = if system.is_empty() || internal { Level::Fail } else { Level::Warn };
        let text = if system.is_empty() {
            trf!("A empresa conhece {host}, mas o computador não está perguntando ao DNS da VPN.", "The company knows {host}, but the computer isn't asking the VPN's DNS.")
        } else {
            trf!("{host} está abrindo o endereço de fora ({}) em vez do da empresa ({}).", "{host} is opening the outside address ({}) instead of the company's ({}).", system[0], vpn_ips[0])
        };
        return Step { level, text, fix };
    }
    if vpn.is_some() {
        return step(Level::Fail, trf!("O nome {host} não existe, nem no DNS da empresa. Confira se está escrito certo.", "The name {host} doesn't exist, not even in the company's DNS. Check the spelling."));
    }
    step(Level::Fail, trf!("O nome {host} não foi encontrado.", "The name {host} was not found."))
}

fn judge_route(r: &Request, ip: IpAddr, dev: Option<String>) -> Step {
    match dev {
        Some(d) if d == r.iface => step(Level::Ok, trf!("O caminho até {ip} passa pela VPN.", "The path to {ip} goes through the VPN.")),
        Some(_) if !is_private(ip) => step(Level::Ok, trf!("{ip} é um endereço da internet e sai pela conexão normal.", "{ip} is an internet address and uses the normal connection.")),
        _ if !r.set_routes => Step {
            level: Level::Fail,
            text: trf!("{ip} não passa pela VPN, porque o perfil está sem as rotas dela.", "{ip} doesn't go through the VPN, because the profile is not using its routes."),
            fix: Some(Fix::UseVpnRoutes),
        },
        _ => step(
            Level::Fail,
            trf!("O gateway não liberou a rede de {ip} para a sua VPN. Peça à TI para incluir essa rede.", "The gateway doesn't include the network of {ip} in your VPN. Ask your IT team to add it."),
        ),
    }
}

fn judge_port(ip: IpAddr, port: u16) -> Step {
    let start = Instant::now();
    match TcpStream::connect_timeout(&SocketAddr::new(ip, port), Duration::from_secs(5)) {
        Ok(_) => step(Level::Ok, trf!("O servidor responde na porta {port} ({} ms).", "The server answers on port {port} ({} ms).", start.elapsed().as_millis())),
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
            step(Level::Fail, trf!("O servidor está no ar, mas nada atende na porta {port}. Confira a porta ou se o serviço está rodando.", "The server is up, but nothing answers on port {port}. Check the port or whether the service is running."))
        }
        Err(_) => step(
            Level::Fail,
            trf!("O servidor não respondeu na porta {port}. Ele pode estar desligado, ou um firewall da empresa bloqueia o seu acesso.", "The server didn't answer on port {port}. It may be off, or a company firewall blocks your access."),
        ),
    }
}

pub fn run(r: &Request) -> Vec<Step> {
    let mut steps = Vec::new();
    let host = r.host.as_deref();
    let is_ip = host.and_then(|h| h.parse::<IpAddr>().ok());
    let name = host.filter(|_| is_ip.is_none());

    let mut answer: Answer = None;
    if r.dns.is_empty() {
        steps.push(step(Level::Warn, tr("O gateway não informou nenhum servidor DNS.", "The gateway didn't provide any DNS server.")));
    }
    for server in &r.dns {
        let a = ask(server, name.unwrap_or("."));
        steps.push(match &a {
            Some(_) => step(Level::Ok, trf!("O DNS da VPN ({server}) responde.", "The VPN's DNS ({server}) answers.")),
            None => step(Level::Fail, trf!("O DNS da VPN ({server}) não responde. Os nomes internos podem não abrir.", "The VPN's DNS ({server}) doesn't answer. Internal names may not open.")),
        });
        if answer.as_ref().is_none_or(Vec::is_empty) && a.is_some() {
            answer = a;
        }
    }

    let mut target = is_ip;
    if let Some(n) = name {
        let system = system_lookup(n);
        let s = judge_name(r, n, &answer, &system);
        let failed = s.level == Level::Fail;
        steps.push(s);
        if failed {
            return steps;
        }
        target = system.iter().find(|i| i.is_ipv4()).or(system.first()).copied();
    }
    if let Some(ip) = target {
        let s = judge_route(r, ip, route_device(ip));
        let failed = s.level == Level::Fail;
        steps.push(s);
        if !failed {
            steps.push(judge_port(ip, r.port));
        }
    }
    steps
}

/// `travessia-vpn diagnose <pedido em base64> <arquivo>`: grava a resposta em JSON no arquivo.
pub fn main(args: &[String]) {
    let [request, file] = args else { return };
    let Some(r) = STANDARD.decode(request).ok().and_then(|b| serde_json::from_slice::<Request>(&b).ok()) else { return };
    let tmp = format!("{file}.tmp");
    if std::fs::write(&tmp, serde_json::to_vec(&run(&r)).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, file);
    }
}

/// Aceita `jira.empresa.com`, `10.0.0.5:22` e `https://jira.empresa.com/tela`.
pub fn parse_target(text: &str) -> Result<(Option<String>, u16), String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok((None, 443));
    }
    let bad = || tr("Endereço inválido. Use algo como jira.empresa.com ou 10.0.0.5:22", "Invalid address. Use something like jira.company.com or 10.0.0.5:22").to_string();
    // Sem o ftp, o "http" padrão esconderia uma porta 80 escrita por extenso.
    let full = if text.contains("://") { text.to_string() } else { format!("https://{text}") };
    let u = url::Url::parse(&full).map_err(|_| bad())?;
    let host = u.host_str().filter(|h| crate::domain::profile::is_valid_host(h)).ok_or_else(bad)?;
    Ok((Some(host.to_string()), u.port_or_known_default().unwrap_or(443)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> Request {
        Request { iface: "ppp0".into(), dns: vec![], host: None, port: 443, set_dns: true, split_dns: false, set_routes: true }
    }
    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn reads_dns_replies() {
        let mut p = query("a.corp");
        p[2] = 0x81;
        p[7] = 2;
        p.extend([0xC0, 12, 0, 5, 0, 1, 0, 0, 0, 9, 0, 2, 0xC0, 12]); // CNAME, ignorado
        p.extend([0xC0, 12, 0, 1, 0, 1, 0, 0, 0, 9, 0, 4, 10, 0, 0, 7]);
        assert_eq!(parse_reply(&p), Some(vec![Ipv4Addr::new(10, 0, 0, 7)]));
        for n in 0..p.len() {
            let _ = parse_reply(&p[..n]); // resposta cortada não pode derrubar o app
        }
        assert_eq!(parse_reply(&query("a.corp")), None);
    }

    #[test]
    fn suggests_the_fix_for_names() {
        let known: Answer = Some(vec![Ipv4Addr::new(10, 0, 0, 7)]);
        let host = "jira.corp.ex.com";
        assert_eq!(judge_name(&req(), host, &known, &[ip("10.0.0.7")]).level, Level::Ok);
        assert_eq!(judge_name(&Request { set_dns: false, ..req() }, host, &known, &[]).fix, Some(Fix::UseVpnDns));
        let split = Request { split_dns: true, ..req() };
        assert_eq!(judge_name(&split, host, &known, &[]).fix, Some(Fix::AddDomain { domain: "corp.ex.com".into() }));
        let outside = judge_name(&split, host, &known, &[ip("200.1.2.3")]);
        assert_eq!(outside.level, Level::Fail);
        assert!(outside.fix.is_some());
        assert_eq!(judge_name(&req(), host, &Some(vec![]), &[]).fix, None);
    }

    #[test]
    fn explains_routes() {
        assert_eq!(judge_route(&req(), ip("10.0.0.7"), Some("ppp0".into())).level, Level::Ok);
        assert_eq!(judge_route(&req(), ip("10.0.0.7"), Some("wlan0".into())).level, Level::Fail);
        assert_eq!(judge_route(&req(), ip("8.8.8.8"), Some("wlan0".into())).level, Level::Ok);
        assert_eq!(judge_route(&Request { set_routes: false, ..req() }, ip("10.0.0.7"), None).fix, Some(Fix::UseVpnRoutes));
    }

    #[test]
    fn domains_and_addresses() {
        assert_eq!(parent_domain("jira.corp.ex.com").as_deref(), Some("corp.ex.com"));
        assert_eq!(parent_domain("ex.com").as_deref(), Some("ex.com"));
        assert_eq!(parent_domain("srv.local").as_deref(), Some("local"));
        assert_eq!(parent_domain("intranet"), None);
        assert_eq!(parse_target("10.0.0.5:22").unwrap(), (Some("10.0.0.5".into()), 22));
        assert_eq!(parse_target("http://jira.ex.com/x").unwrap(), (Some("jira.ex.com".into()), 80));
        assert_eq!(parse_target("").unwrap(), (None, 443));
        assert!(parse_target("a b").is_err());
    }
}
