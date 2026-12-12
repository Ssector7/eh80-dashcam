mod common;

use common::{KEY, client, code, ok};
use eh80_camera::Error;
use eh80_camera::bsj::BsjClient;
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn get_envia_cabecalhos_padrao_e_query() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/teste"))
        .and(header("key", KEY))
        .and(header("version", "1.0"))
        .and(header("Accept-Language", "pt"))
        .and(query_param("a", "1"))
        .respond_with(ok(json!({ "ola": "mundo" })))
        .expect(1)
        .mount(&server)
        .await;

    let data: Value = client(&server)
        .get("/teste", &[("a", "1".into())])
        .await
        .unwrap();
    assert_eq!(data["ola"], "mundo");
}

#[tokio::test]
async fn post_envia_corpo_json() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/teste"))
        .and(header("key", KEY))
        .and(wiremock::matchers::body_json(json!({ "x": 1 })))
        .respond_with(ok(json!(true)))
        .expect(1)
        .mount(&server)
        .await;

    let data: bool = client(&server)
        .post("/teste", &json!({ "x": 1 }))
        .await
        .unwrap();
    assert!(data);
}

#[tokio::test]
async fn codigo_504_vira_chave_invalida() {
    let server = MockServer::start().await;
    Mock::given(path("/api/teste"))
        .respond_with(code(504, "Access code missing"))
        .mount(&server)
        .await;

    let err = client(&server)
        .get::<Value>("/teste", &[])
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::InvalidKey(ref m) if m == "Access code missing"),
        "{err:?}"
    );
}

#[tokio::test]
async fn outros_codigos_viram_erros_tipados() {
    let server = MockServer::start().await;
    for (c, nome) in [(400, "400"), (401, "401"), (505, "505"), (500, "500")] {
        Mock::given(path(format!("/api/{nome}")))
            .respond_with(code(c, "msg"))
            .mount(&server)
            .await;
    }
    let c = client(&server);

    let e = |p: &'static str| {
        let c = c.clone();
        async move { c.get::<Value>(p, &[]).await.unwrap_err() }
    };
    assert!(matches!(e("/400").await, Error::BadRequest(_)));
    assert!(matches!(e("/401").await, Error::Unauthorized(_)));
    assert!(matches!(e("/505").await, Error::PlatformTimeout(_)));
    assert!(matches!(e("/500").await, Error::Platform { code: 500, .. }));
}

#[tokio::test]
async fn repete_quando_recebe_503_e_depois_funciona() {
    let server = MockServer::start().await;
    Mock::given(path("/api/teste"))
        .respond_with(code(503, "too frequently"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(path("/api/teste"))
        .respond_with(ok(json!("certo")))
        .mount(&server)
        .await;

    let data: String = client(&server).get("/teste", &[]).await.unwrap();
    assert_eq!(data, "certo");
}

#[tokio::test]
async fn desiste_do_503_depois_das_tentativas() {
    let server = MockServer::start().await;
    Mock::given(path("/api/teste"))
        .respond_with(ResponseTemplate::new(503).set_body_string("Service Unavailable"))
        .expect(3) // 1 tentativa + 2 repetições
        .mount(&server)
        .await;

    let err = client(&server)
        .get::<Value>("/teste", &[])
        .await
        .unwrap_err();
    assert!(matches!(err, Error::RateLimited(_)), "{err:?}");
}

#[tokio::test]
async fn resposta_sem_data_vira_erro() {
    let server = MockServer::start().await;
    Mock::given(path("/api/teste"))
        .respond_with(ok(Value::Null))
        .mount(&server)
        .await;

    let err = client(&server)
        .get::<Value>("/teste", &[])
        .await
        .unwrap_err();
    assert!(matches!(err, Error::EmptyData), "{err:?}");
}

#[test]
fn debug_nao_vaza_a_chave() {
    let c = BsjClient::new(KEY).unwrap();
    assert!(!format!("{c:?}").contains(KEY));
}

#[test]
fn chave_com_caractere_invalido_e_rejeitada() {
    assert!(matches!(
        BsjClient::new("chave\ncom quebra"),
        Err(Error::InvalidKey(_))
    ));
}
