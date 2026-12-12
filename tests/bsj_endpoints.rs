mod common;

use common::{client, ok};
use serde_json::json;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer};

#[tokio::test]
async fn tempo_real_envia_ids_e_guarda_campos_extras() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/monitor/getRealTimeInfo"))
        .and(body_json(
            json!({ "queryType": "1", "queryParams": ["1", "2"] }),
        ))
        .respond_with(ok(json!({
            "onlineNum": 1, "offlineNum": 1,
            "list": [{
                "terminalNo": "1", "plate": "eh80", "vehicleState": 2,
                "lon": -46.63, "lat": -23.55, "posState": 1,
                "power": "80%", "campoNovo": [1, 2]
            }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let info = client(&server).real_time_info(&["1", "2"]).await.unwrap();
    assert_eq!(info.online_num, Some(1));
    assert_eq!(info.list[0].lat, Some(-23.55));
    assert_eq!(info.list[0].extra["power"], "80%");
    assert!(info.list[0].extra.contains_key("campoNovo"));
}

#[tokio::test]
async fn acordar_junta_ids_com_virgula() {
    let server = MockServer::start().await;
    Mock::given(path("/api/command/wakenDevice"))
        .and(query_param("terminalNo", "1,2"))
        .respond_with(ok(json!({
            "successList": [{ "terminalNo": 1, "commandNo": "a" }],
            "failList": [{ "terminalNo": "2", "failMsg": "vehicle.not.permission" }]
        })))
        .mount(&server)
        .await;

    let d = client(&server).wake_device(&["1", "2"]).await.unwrap();
    assert_eq!(d.success_list[0].terminal_no, "1"); // número vira texto
    assert_eq!(d.success_list[0].command_no.as_deref(), Some("a"));
    assert_eq!(d.fail_list.len(), 1);
}

#[tokio::test]
async fn foto_na_hora_usa_canal_e_resolucao() {
    let server = MockServer::start().await;
    Mock::given(path("/api/command/instantShot"))
        .and(query_param("terminalNo", "1"))
        .and(query_param("text", "3,5"))
        .respond_with(ok(json!({ "successList": [], "failList": [] })))
        .expect(1)
        .mount(&server)
        .await;

    client(&server).instant_shot(&["1"], 3, 5).await.unwrap();
}

#[tokio::test]
async fn resultado_do_comando() {
    let server = MockServer::start().await;
    Mock::given(path("/api/command/getResult"))
        .and(query_param("commandNo", "abc"))
        .respond_with(ok(json!({
            "commandNo": "abc", "result": "FAIL", "failResult": "timeout", "cmdType": 8107
        })))
        .mount(&server)
        .await;

    let r = client(&server).command_result("abc").await.unwrap();
    assert_eq!(r.result.as_deref(), Some("FAIL"));
    assert!(r.extra.contains_key("cmdType"));
}

#[tokio::test]
async fn token_temporario_de_video() {
    let server = MockServer::start().await;
    Mock::given(path("/api/video/getAvSdkTempTk"))
        .respond_with(ok(
            json!({ "tempTk": "t0k3n", "createTime": "2026-12-12 17:00:00" }),
        ))
        .mount(&server)
        .await;

    let t = client(&server).av_sdk_temp_token().await.unwrap();
    assert_eq!(t.temp_tk, "t0k3n");
}
