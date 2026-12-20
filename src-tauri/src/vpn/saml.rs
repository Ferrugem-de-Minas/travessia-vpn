//! Servidor HTTP mínimo em 127.0.0.1:<porta> que recebe o redirecionamento do
//! FortiGate no fim do login SAML: GET /?id=<id-da-sessão>.
//! Ao contrário do --saml-login do openfortivpn, não tem prazo: espera o tempo
//! que o login (com MFA) levar, até o usuário cancelar.

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

use crate::i18n::tr;

const PAGE_OK: &str = r#"<!DOCTYPE html><html lang="{lang}"><head><meta charset="utf-8"><title>Travessia</title>
<style>body{font-family:system-ui,sans-serif;background:#f4efe6;color:#2b2620;display:grid;place-items:center;height:100vh;margin:0}
.c{background:#fff;padding:32px 40px;border-radius:14px;box-shadow:0 6px 30px #0001;text-align:center}
h1{font-size:20px;margin:0 0 8px;color:#1f6f5c}</style></head>
<body><div class="c"><h1>{title}</h1><p>{text}</p></div>
<script>setTimeout(()=>window.close(),4000)</script></body></html>"#;

const PAGE_BAD: &str = r#"<!DOCTYPE html><html lang="{lang}"><head><meta charset="utf-8"><title>Travessia</title></head>
<body style="font-family:system-ui,sans-serif"><p>{text}</p></body></html>"#;

/// Preenche a página no idioma do sistema.
fn page(template: &str, title: &str, text: &str) -> String {
    template
        .replace("{lang}", tr("pt-BR", "en"))
        .replace("{title}", title)
        .replace("{text}", text)
}

/// Lê a primeira linha do pedido e devolve o id, se for "GET /?id=...".
pub fn parse_request_line(req: &str) -> Option<String> {
    let line = req.lines().next()?;
    let mut parts = line.split_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let target = parts.next()?;
    let query = target.strip_prefix("/?").or_else(|| target.strip_prefix("/remote/saml?"))?;
    for pair in query.split('&') {
        if let Some(v) = pair.strip_prefix("id=") {
            if !v.is_empty()
                && v.len() <= 1024
                && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                return Some(v.to_string());
            }
        }
    }
    None
}

async fn respond(mut s: TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    let _ = s.write_all(resp.as_bytes()).await;
    let _ = s.shutdown().await;
}

/// Abre a porta. Separado de `wait_for_id` para o erro de "porta ocupada"
/// aparecer antes de abrir o navegador.
pub async fn bind(port: u16) -> Result<TcpListener, String> {
    TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::AddrInUse {
            crate::trf!(
                "A porta {port} já está em uso. Feche outro cliente VPN que esteja aberto (ou um openfortivpn rodando) e tente de novo.", "Port {port} is already in use. Close any other open VPN client (or a running openfortivpn) and try again."
            )
        } else {
            crate::trf!("Não consegui abrir a porta {port} para receber o login: {e}", "Couldn't open port {port} to receive the login: {e}")
        }
    })
}

/// Espera o redirecionamento com o id. Retorna None se `cancel` virar true.
pub async fn wait_for_id(listener: TcpListener, mut cancel: watch::Receiver<bool>) -> Option<String> {
    loop {
        tokio::select! {
            _ = cancel.changed() => {
                if *cancel.borrow() { return None; }
            }
            acc = listener.accept() => {
                let Ok((mut sock, _)) = acc else { continue };
                let mut buf = vec![0u8; 8192];
                let n = match tokio::time::timeout(std::time::Duration::from_secs(10), sock.read(&mut buf)).await {
                    Ok(Ok(n)) => n,
                    _ => continue,
                };
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                match parse_request_line(&req) {
                    Some(id) => {
                        respond(sock, "200 OK", &page(PAGE_OK, tr("Login recebido", "Login received"), tr("Pode fechar esta aba e voltar para o Travessia.", "You can close this tab and go back to Travessia."))).await;
                        return Some(id);
                    }
                    None => respond(sock, "404 Not Found", &page(PAGE_BAD, "", tr("Este endereço só recebe o retorno do login da VPN.", "This address only receives the VPN login response."))).await,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_id() {
        assert_eq!(
            parse_request_line("GET /?id=AbC-123 HTTP/1.1\r\nHost: x\r\n").as_deref(),
            Some("AbC-123")
        );
        assert_eq!(
            parse_request_line("GET /?foo=1&id=zz9 HTTP/1.1\r\n").as_deref(),
            Some("zz9")
        );
        assert_eq!(parse_request_line("GET /favicon.ico HTTP/1.1\r\n"), None);
        assert_eq!(parse_request_line("GET /?id=a%20b HTTP/1.1\r\n"), None);
        assert_eq!(parse_request_line("POST /?id=a HTTP/1.1\r\n"), None);
    }
}
