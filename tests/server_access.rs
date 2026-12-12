//! Fontes de permissão: cache e a consulta à plataforma BSJ (servidor simulado).

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::{client, code, ok};
use eh80_camera::Error;
use eh80_camera::bsj::BsjDeviceAccess;
use eh80_camera::server::access::{BoxFuture, CachedDeviceAccess, DeviceAccess};
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer};

/// Fonte falsa que conta quantas vezes foi consultada.
struct Counting {
    calls: Arc<AtomicUsize>,
    fail: bool,
}

impl DeviceAccess for Counting {
    fn devices_for<'a>(
        &'a self,
        _user_id: &'a str,
    ) -> BoxFuture<'a, eh80_camera::Result<Arc<Vec<String>>>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                Err(Error::Access("fora do ar".into()))
            } else {
                Ok(Arc::new(vec!["111".into()]))
            }
        })
    }
}

fn counting(fail: bool) -> (Arc<AtomicUsize>, Counting) {
    let calls = Arc::new(AtomicUsize::new(0));
    (Arc::clone(&calls), Counting { calls, fail })
}

#[tokio::test]
async fn cache_guarda_a_resposta_pelo_tempo_configurado() {
    let (calls, inner) = counting(false);
    let access = CachedDeviceAccess::new(inner, Duration::from_secs(60));
    access.devices_for("1").await.unwrap();
    access.devices_for("1").await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    access.devices_for("2").await.unwrap(); // outro usuário, outra entrada
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn ttl_zero_consulta_a_cada_vez() {
    let (calls, inner) = counting(false);
    let access = CachedDeviceAccess::new(inner, Duration::ZERO);
    access.devices_for("1").await.unwrap();
    access.devices_for("1").await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn erro_nao_entra_no_cache() {
    let (calls, inner) = counting(true);
    let access = CachedDeviceAccess::new(inner, Duration::from_secs(60));
    for _ in 0..2 {
        assert!(access.devices_for("1").await.is_err());
    }
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn bsj_lista_as_cameras_do_usuario_ordenadas() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/vehicle/getChildVehicle"))
        .and(query_param("userId", "26"))
        .respond_with(ok(json!([
            { "vehicleId": 2, "plate": "b", "terminalNo": "222" },
            { "vehicleId": 1, "plate": "a", "terminalNo": 111 },
            { "vehicleId": 3, "plate": "c", "terminalNo": "222" }
        ])))
        .expect(1)
        .mount(&server)
        .await;

    let access = BsjDeviceAccess::new(Arc::new(client(&server)));
    assert_eq!(*access.devices_for("26").await.unwrap(), ["111", "222"]);
}

#[tokio::test]
async fn bsj_ignora_ids_invalidos() {
    let server = MockServer::start().await;
    Mock::given(path("/api/vehicle/getChildVehicle"))
        .respond_with(ok(json!([
            { "vehicleId": 1, "terminalNo": "1,2" },
            { "vehicleId": 2, "terminalNo": "" },
            { "vehicleId": 3, "terminalNo": "abc def" },
            { "vehicleId": 4, "terminalNo": "333" },
            { "vehicleId": 5, "terminalNo": null }
        ])))
        .mount(&server)
        .await;

    let access = BsjDeviceAccess::new(Arc::new(client(&server)));
    assert_eq!(*access.devices_for("26").await.unwrap(), ["333"]);
}

#[tokio::test]
async fn bsj_id_de_usuario_nao_numerico_nao_chega_a_plataforma() {
    let server = MockServer::start().await; // sem mocks: qualquer chamada falharia
    let access = BsjDeviceAccess::new(Arc::new(client(&server)));
    for ruim in ["rafa", "1,2", "26 ", "../x", "", "1e3"] {
        assert!(
            access.devices_for(ruim).await.unwrap().is_empty(),
            "{ruim:?}"
        );
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn bsj_usuario_fora_da_arvore_ou_sem_dados_nao_tem_cameras() {
    let server = MockServer::start().await;
    Mock::given(query_param("userId", "99"))
        .respond_with(code(401, "No permission operate user"))
        .mount(&server)
        .await;
    Mock::given(query_param("userId", "5"))
        .respond_with(ok(json!(null)))
        .mount(&server)
        .await;

    let access = BsjDeviceAccess::new(Arc::new(client(&server)));
    assert!(access.devices_for("99").await.unwrap().is_empty());
    assert!(access.devices_for("5").await.unwrap().is_empty());
}

#[tokio::test]
async fn bsj_chave_invalida_e_erro_e_nao_lista_vazia() {
    let server = MockServer::start().await;
    Mock::given(path("/api/vehicle/getChildVehicle"))
        .respond_with(code(504, "Author key invalid"))
        .mount(&server)
        .await;

    let access = BsjDeviceAccess::new(Arc::new(client(&server)));
    assert!(matches!(
        access.devices_for("26").await.unwrap_err(),
        Error::InvalidKey(_)
    ));
}
