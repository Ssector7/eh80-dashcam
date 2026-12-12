//! Cliente de permissões: consulta a aplicação original (servidor simulado).

use std::time::Duration;

use eh80_camera::Error;
use eh80_camera::server::access::{DeviceAccess, HttpDeviceAccess};
use eh80_camera::server::config::{AccessConfig, parse_access_url};
use serde_json::json;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn client(server: &MockServer, api_key: Option<&str>, ttl: Duration) -> HttpDeviceAccess {
    HttpDeviceAccess::new(&AccessConfig {
        url: parse_access_url(&server.uri()).unwrap(),
        api_key: api_key.map(Into::into),
        cache_ttl: ttl,
    })
    .unwrap()
}

#[tokio::test]
async fn busca_ordena_e_envia_a_chave_de_servico() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/users/rafa/devices"))
        .and(header("authorization", "Bearer chave-de-servico"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "devices": ["222", "111", "111"] })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let access = client(&server, Some("chave-de-servico"), Duration::from_secs(60));
    let devices = access.devices_for("rafa").await.unwrap();
    assert_eq!(*devices, ["111", "222"]); // ordenado e sem repetição
}

#[tokio::test]
async fn ignora_ids_invalidos_da_lista() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "devices": ["111", "1,2", "", "abc def", "9".repeat(33)] })),
        )
        .mount(&server)
        .await;

    let access = client(&server, None, Duration::from_secs(60));
    assert_eq!(*access.devices_for("rafa").await.unwrap(), ["111"]);
}

#[tokio::test]
async fn guarda_a_resposta_no_cache_pelo_tempo_configurado() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "devices": ["111"] })))
        .expect(1) // a segunda chamada sai do cache
        .mount(&server)
        .await;

    let access = client(&server, None, Duration::from_secs(60));
    access.devices_for("rafa").await.unwrap();
    access.devices_for("rafa").await.unwrap();
}

#[tokio::test]
async fn sem_cache_consulta_a_cada_vez() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "devices": ["111"] })))
        .expect(2)
        .mount(&server)
        .await;

    let access = client(&server, None, Duration::ZERO);
    access.devices_for("rafa").await.unwrap();
    access.devices_for("rafa").await.unwrap();
}

#[tokio::test]
async fn usuario_desconhecido_nao_tem_cameras() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let access = client(&server, None, Duration::from_secs(60));
    assert!(access.devices_for("fantasma").await.unwrap().is_empty());
}

#[tokio::test]
async fn erro_da_aplicacao_nao_vira_lista_vazia_nem_entra_no_cache() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(500))
        .expect(2) // falhou, então a segunda chamada tenta de novo
        .mount(&server)
        .await;

    let access = client(&server, None, Duration::from_secs(60));
    for _ in 0..2 {
        let err = access.devices_for("rafa").await.unwrap_err();
        assert!(matches!(err, Error::Access(_)), "{err:?}");
    }
}

#[tokio::test]
async fn resposta_ilegivel_e_erro() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("não é json"))
        .mount(&server)
        .await;

    let access = client(&server, None, Duration::from_secs(60));
    assert!(matches!(
        access.devices_for("rafa").await.unwrap_err(),
        Error::Access(_)
    ));
}

#[tokio::test]
async fn id_do_usuario_vai_codificado_e_nao_abre_outro_caminho() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "devices": [] })))
        .mount(&server)
        .await;

    let access = client(&server, None, Duration::ZERO);
    access.devices_for("../admin?x=1#y").await.unwrap();

    let requests = server.received_requests().await.unwrap();
    let url = requests[0].url.as_str();
    assert!(url.ends_with("/devices"), "{url}");
    assert!(
        !url.contains("/../") && !url.contains("?x=1") && !url.contains('#'),
        "{url}"
    );
    assert_eq!(requests[0].url.query(), None);
}

#[test]
fn url_da_aplicacao_exige_https_exceto_localhost() {
    assert!(parse_access_url("https://app.exemplo.com/api").is_ok());
    assert!(parse_access_url("http://localhost:8080").is_ok());
    assert!(parse_access_url("http://127.0.0.1:8080").is_ok());
    assert!(parse_access_url("http://app.exemplo.com/api").is_err());
    assert!(parse_access_url("ftp://app.exemplo.com").is_err());
    assert!(parse_access_url("não é url").is_err());
}
