mod common;

use std::sync::Arc;

use common::{KEY, client, code, ok};
use eh80_camera::Error;
use eh80_camera::bsj::BsjAuthenticator;
use eh80_camera::server::login::Authenticator;
use serde_json::json;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer};

async fn mock_login(server: &MockServer, reply: wiremock::ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/api/user/getUserKey"))
        .and(header("key", KEY)) // a plataforma real exige o cabeçalho
        .and(body_json(
            json!({ "userName": "ana", "password": "s3nha!" }),
        ))
        .respond_with(reply)
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn credenciais_certas_devolvem_so_o_id_do_usuario() {
    let server = MockServer::start().await;
    mock_login(
        &server,
        ok(json!({ "userId": 123, "userKey": "chave-secreta-do-usuario" })),
    )
    .await;

    let id = client(&server).verify_user("ana", "s3nha!").await.unwrap();
    assert_eq!(id, 123);
}

#[tokio::test]
async fn autenticador_traduz_o_resultado() {
    let server = MockServer::start().await;
    mock_login(&server, ok(json!({ "userId": 123, "userKey": "k" }))).await;
    let auth = BsjAuthenticator::new(Arc::new(client(&server)));
    assert_eq!(
        auth.authenticate("ana", "s3nha!").await.unwrap().as_deref(),
        Some("123")
    );
}

#[tokio::test]
async fn senha_errada_vira_none() {
    let server = MockServer::start().await;
    mock_login(&server, code(400, "The user name or password is incorrect")).await;
    let auth = BsjAuthenticator::new(Arc::new(client(&server)));
    assert_eq!(auth.authenticate("ana", "s3nha!").await.unwrap(), None);
}

#[tokio::test]
async fn falha_da_plataforma_nao_vira_senha_errada() {
    for reply in [
        code(504, "Author key invalid"),
        code(401, "IP verification failed"),
        code(500, "erro"),
    ] {
        let server = MockServer::start().await;
        mock_login(&server, reply).await;
        let auth = BsjAuthenticator::new(Arc::new(client(&server)));
        let err = auth.authenticate("ana", "s3nha!").await.unwrap_err();
        assert!(!matches!(err, Error::BadRequest(_)), "{err:?}");
    }
}

#[tokio::test]
async fn resposta_sem_id_e_erro() {
    let server = MockServer::start().await;
    mock_login(&server, ok(json!({ "userKey": "k" }))).await;
    assert!(client(&server).verify_user("ana", "s3nha!").await.is_err());
}

// ---- Usuário ainda ativo (renovação do token) ----

async fn mock_child_vehicles(server: &MockServer, reply: wiremock::ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path("/api/vehicle/getChildVehicle"))
        .and(query_param("userId", "26"))
        .respond_with(reply)
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn usuario_da_conta_continua_ativo_mesmo_sem_cameras() {
    let server = MockServer::start().await;
    mock_child_vehicles(&server, ok(json!([]))).await;
    let auth = BsjAuthenticator::new(Arc::new(client(&server)));
    assert!(auth.is_active("26").await.unwrap());
}

#[tokio::test]
async fn usuario_fora_da_conta_fica_inativo() {
    let server = MockServer::start().await;
    mock_child_vehicles(&server, code(401, "Unauthorized")).await;
    let auth = BsjAuthenticator::new(Arc::new(client(&server)));
    assert!(!auth.is_active("26").await.unwrap());
}

#[tokio::test]
async fn falha_da_plataforma_nao_vira_usuario_inativo() {
    let server = MockServer::start().await;
    mock_child_vehicles(&server, code(504, "Author key invalid")).await;
    let auth = BsjAuthenticator::new(Arc::new(client(&server)));
    assert!(auth.is_active("26").await.is_err());
}

#[tokio::test]
async fn id_nao_numerico_e_inativo_sem_chamar_a_plataforma() {
    let server = MockServer::start().await; // sem mocks: qualquer chamada falharia
    let auth = BsjAuthenticator::new(Arc::new(client(&server)));
    for id in ["rafa", "1,2", ""] {
        assert!(!auth.is_active(id).await.unwrap(), "{id:?}");
    }
}
