//! Teste de ponta a ponta do login SAML contra um gateway falso.
//! Rode com: TRAVESSIA_MOCK=127.0.0.1:10443 TRAVESSIA_MOCK_DIGEST=<sha256> cargo test e2e -- --ignored

use super::{saml, tls};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn saml_flow_against_mock_gateway() {
    let gw = std::env::var("TRAVESSIA_MOCK").expect("TRAVESSIA_MOCK");
    let digest = std::env::var("TRAVESSIA_MOCK_DIGEST").expect("TRAVESSIA_MOCK_DIGEST");
    let (host, port) = gw.split_once(':').unwrap();
    let port: u16 = port.parse().unwrap();

    // 1) Servidor local de retorno, como no app.
    let listener = saml::bind(8020).await.unwrap();
    let (_tx, rx) = tokio::sync::watch::channel(false);
    let waiter = tokio::spawn(saml::wait_for_id(listener, rx));

    // 2) "Navegador": segue o redirecionamento do gateway até 127.0.0.1:8020.
    let url = format!("https://{host}:{port}/remote/saml/start?redirect=1");
    let out = tokio::process::Command::new("curl")
        .args(["-sk", "-L", "--noproxy", "*", "--max-time", "20", &url])
        .output()
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("Login recebido"));
    let id = waiter.await.unwrap().expect("id");
    assert_eq!(id, "TESTid-123");

    // 3) Sem confiar no certificado: tem que recusar e mostrar a impressão digital.
    let (h, i) = (host.to_string(), id.clone());
    let r = tokio::task::spawn_blocking(move || tls::exchange_saml_id(&h, port, &i, &[])).await.unwrap();
    match r {
        Err(tls::ExchangeError::UntrustedCert(d)) => assert_eq!(d, digest),
        other => panic!("esperava UntrustedCert, veio {other:?}"),
    }

    // 4) Confiando no certificado: recebe o cookie.
    let (h, i, d) = (host.to_string(), id, vec![digest]);
    let cookie = tokio::task::spawn_blocking(move || tls::exchange_saml_id(&h, port, &i, &d)).await.unwrap().unwrap();
    assert_eq!(cookie, "FakeCookie%2Fabc==");
}
