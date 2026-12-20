//! Troca o "id" que o FortiGate entrega no fim do login SAML pelo cookie de sessão
//! (SVPNCOOKIE), com um GET em https://<gateway>/remote/saml/auth_id?id=<id>.
//!
//! A validação do certificado segue a mesma ideia do openfortivpn: primeiro a cadeia
//! normal (certificados do sistema). Se falhar, aceita só se o SHA-256 do certificado
//! (em DER) estiver na lista de impressões digitais confiáveis do perfil.

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum ExchangeError {
    #[error("{text} (SHA-256: {0})", text = crate::i18n::tr("o certificado do gateway não é confiável pelo sistema", "the system doesn't trust the gateway certificate"))]
    UntrustedCert(String),
    #[error("{0}")]
    Other(String),
}

#[derive(Debug)]
struct PinningVerifier {
    inner: Arc<WebPkiServerVerifier>,
    trusted: Vec<String>,
    seen_digest: Mutex<Option<String>>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

pub fn cert_digest(der: &[u8]) -> String {
    hex::encode(Sha256::digest(der))
}

impl ServerCertVerifier for PinningVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let digest = cert_digest(end_entity.as_ref());
        *self.seen_digest.lock().unwrap() = Some(digest.clone());
        match self
            .inner
            .verify_server_cert(end_entity, intermediates, server_name, ocsp, now)
        {
            Ok(ok) => Ok(ok),
            Err(e) => {
                if self.trusted.iter().any(|d| d == &digest) {
                    Ok(ServerCertVerified::assertion())
                } else {
                    Err(e)
                }
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn root_store() -> RootCertStore {
    let mut roots = RootCertStore::empty();
    let found = rustls_native_certs::load_native_certs();
    for cert in found.certs {
        let _ = roots.add(cert);
    }
    roots
}

/// Extrai o valor de SVPNCOOKIE dos cabeçalhos Set-Cookie de uma resposta HTTP.
/// Ignora o cookie vazio que o gateway manda para apagar sessões antigas.
pub fn find_svpn_cookie(headers: &str) -> Option<String> {
    for line in headers.split("\r\n") {
        let Some((name, value)) = line.split_once(':') else { continue };
        if !name.trim().eq_ignore_ascii_case("set-cookie") {
            continue;
        }
        let value = value.trim();
        if let Some(rest) = value.strip_prefix("SVPNCOOKIE=") {
            let v = rest.split(';').next().unwrap_or("").trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Faz a troca do id pelo cookie. Bloqueante: chame com spawn_blocking.
pub fn exchange_saml_id(
    host: &str,
    port: u16,
    id: &str,
    trusted: &[String],
) -> Result<String, ExchangeError> {
    if id.is_empty() || id.len() > 1024 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(ExchangeError::Other(crate::i18n::tr("o id de sessão SAML recebido é inválido", "the SAML session id received is invalid").into()));
    }
    // O provider "ring" não tem troca de chaves pós-quântica; os FortiGates também não usam,
    // e ele compila sem cmake/nasm, o que facilita o build no Ubuntu.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let inner = WebPkiServerVerifier::builder_with_provider(Arc::new(root_store()), provider.clone())
        .build()
        .map_err(|e| ExchangeError::Other(crate::trf!("não consegui carregar os certificados do sistema: {e}", "couldn't load the system certificates: {e}")))?;
    let verifier = Arc::new(PinningVerifier {
        inner,
        trusted: trusted.to_vec(),
        seen_digest: Mutex::new(None),
        provider: provider.clone(),
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| ExchangeError::Other(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(verifier.clone())
        .with_no_client_auth();

    let server_name = ServerName::try_from(host.to_string())
        .map_err(|_| ExchangeError::Other(crate::i18n::tr("nome do gateway inválido", "invalid gateway name").into()))?;
    let mut conn = ClientConnection::new(Arc::new(config), server_name)
        .map_err(|e| ExchangeError::Other(e.to_string()))?;

    let addr = (host, port)
        .to_socket_addrs()
        .map_err(|e| ExchangeError::Other(crate::trf!("não encontrei o gateway {host}: {e}", "couldn't find the gateway {host}: {e}")))?
        .next()
        .ok_or_else(|| ExchangeError::Other(crate::trf!("não encontrei o gateway {host}", "couldn't find the gateway {host}")))?;
    let mut sock = TcpStream::connect_timeout(&addr, Duration::from_secs(15))
        .map_err(|e| ExchangeError::Other(crate::trf!("não consegui conectar em {host}:{port}: {e}", "couldn't connect to {host}:{port}: {e}")))?;
    sock.set_read_timeout(Some(Duration::from_secs(30))).ok();
    sock.set_write_timeout(Some(Duration::from_secs(30))).ok();
    let mut tls = rustls::Stream::new(&mut conn, &mut sock);

    let host_header = if port == 443 { host.to_string() } else { format!("{host}:{port}") };
    let req = format!(
        "GET /remote/saml/auth_id?id={id} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: Mozilla/5.0 Travessia-VPN\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );

    let io_result = tls.write_all(req.as_bytes()).and_then(|_| {
        let mut buf = Vec::new();
        // Lê até 64 KiB; só os cabeçalhos interessam.
        let mut chunk = [0u8; 8192];
        loop {
            match tls.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 65536 {
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && !buf.is_empty() => break,
                Err(e) => return Err(e),
            }
        }
        Ok(buf)
    });

    let buf = match io_result {
        Ok(b) => b,
        Err(e) => {
            let is_cert = e
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<rustls::Error>())
                .map(|re| matches!(re, rustls::Error::InvalidCertificate(_)))
                .unwrap_or(false);
            if is_cert {
                if let Some(d) = verifier.seen_digest.lock().unwrap().clone() {
                    return Err(ExchangeError::UntrustedCert(d));
                }
            }
            return Err(ExchangeError::Other(crate::trf!("falha na conexão segura com o gateway: {e}", "the secure connection to the gateway failed: {e}")));
        }
    };

    let text = String::from_utf8_lossy(&buf);
    let head = text.split("\r\n\r\n").next().unwrap_or("");
    let status = head.lines().next().unwrap_or("");
    if let Some(c) = find_svpn_cookie(head) {
        return Ok(c);
    }
    Err(ExchangeError::Other(crate::trf!(
        "o gateway não devolveu o cookie de sessão (resposta: {status}). O login SAML pode ter expirado; tente de novo.", "the gateway didn't return the session cookie (response: {status}). The SAML login may have expired; try again."
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cookie() {
        let h = "HTTP/1.1 200 OK\r\nSet-Cookie: SVPNCOOKIE=; path=/; expires=Thu, 01 Jan 1970\r\nset-cookie: SVPNCOOKIE=abc%2Fdef==; path=/; secure; httponly\r\n";
        assert_eq!(find_svpn_cookie(h).as_deref(), Some("abc%2Fdef=="));
    }

    #[test]
    fn no_cookie() {
        assert_eq!(find_svpn_cookie("HTTP/1.1 302 Found\r\nLocation: /\r\n"), None);
    }

    #[test]
    fn digest_hex() {
        assert_eq!(
            cert_digest(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
