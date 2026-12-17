mod common;

use std::time::Duration;

use common::{client, ok};
use eh80_camera::Error;
use eh80_camera::domain::{
    CameraProvider, Command, CommandId, CommandStatus, DeviceId, DeviceStatus, PositionFix,
};
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer};

#[tokio::test]
async fn snapshot_traduz_a_resposta_para_o_dominio() {
    let server = MockServer::start().await;
    Mock::given(path("/api/monitor/getRealTimeInfo"))
        .respond_with(ok(json!({
            "list": [{
                "vehicleId": 7, "terminalNo": "01234567890", "plate": "eh80",
                "vehicleState": 2, "lon": -46.63, "lat": -23.55, "speed": 0,
                "direct": 90, "high": 760, "posState": 1,
                "devTime": "2026-12-12 17:00:00", "gsmSinMode": 3
            }]
        })))
        .mount(&server)
        .await;

    let snaps = client(&server)
        .snapshots(&[DeviceId::new("01234567890")])
        .await
        .unwrap();

    let s = &snaps[0];
    assert_eq!(s.device_id.as_str(), "01234567890");
    assert_eq!(s.name, "eh80");
    assert_eq!(s.status, DeviceStatus::Parked);
    assert_eq!(s.fix, PositionFix::Gnss);
    let c = s.coordinates.unwrap();
    assert_eq!((c.latitude, c.longitude), (-23.55, -46.63));
    assert_eq!(s.altitude_m, Some(760.0));
    assert_eq!(
        s.device_time.unwrap().to_rfc3339(),
        "2026-12-12T17:00:00+00:00"
    );
    assert_eq!(s.signal_quality, Some(3));
}

#[tokio::test]
async fn hora_da_camera_usa_o_fuso_configurado() {
    let server = MockServer::start().await;
    Mock::given(path("/api/monitor/getRealTimeInfo"))
        .respond_with(ok(json!({
            "list": [{ "terminalNo": "1", "plate": "x", "vehicleState": 5,
                       "posState": 0, "devTime": "2026-12-14 21:19:50" }]
        })))
        .mount(&server)
        .await;

    let brasilia = chrono::FixedOffset::west_opt(3 * 3600).unwrap();
    let snaps = client(&server)
        .with_device_offset(brasilia)
        .snapshots(&[DeviceId::new("1")])
        .await
        .unwrap();

    // Câmera em Brasília: 21:19:50 local é 00:19:50 UTC do dia seguinte.
    assert_eq!(
        snaps[0].device_time.unwrap().to_rfc3339(),
        "2026-12-15T00:19:50+00:00"
    );
}

#[tokio::test]
async fn sem_posicao_nao_devolve_coordenadas() {
    let server = MockServer::start().await;
    Mock::given(path("/api/monitor/getRealTimeInfo"))
        .respond_with(ok(json!({
            "list": [{ "terminalNo": "1", "plate": "x", "vehicleState": 0,
                       "lon": 0, "lat": 0, "posState": 0 }]
        })))
        .mount(&server)
        .await;

    let snaps = client(&server)
        .snapshots(&[DeviceId::new("1")])
        .await
        .unwrap();
    assert_eq!(snaps[0].coordinates, None);
    assert_eq!(snaps[0].fix, PositionFix::None);
    assert_eq!(snaps[0].status, DeviceStatus::Offline);
}

#[tokio::test]
async fn codigos_desconhecidos_nao_quebram() {
    let server = MockServer::start().await;
    Mock::given(path("/api/monitor/getRealTimeInfo"))
        .respond_with(ok(json!({
            "list": [{ "terminalNo": "1", "vehicleState": 99, "posState": 42,
                       "lon": 1, "lat": 2 }]
        })))
        .mount(&server)
        .await;

    let s = &client(&server)
        .snapshots(&[DeviceId::new("1")])
        .await
        .unwrap()[0];
    assert_eq!(s.status, DeviceStatus::Unknown(99));
    assert_eq!(s.fix, PositionFix::Unknown(42));
}

#[tokio::test]
async fn pos_state_5_e_desconhecido_mas_mantem_coordenadas() {
    let server = MockServer::start().await;
    Mock::given(path("/api/monitor/getRealTimeInfo"))
        .respond_with(ok(json!({
            "list": [{ "terminalNo": "1", "vehicleState": 0, "posState": 5,
                       "lon": -46.63, "lat": -23.55 }]
        })))
        .mount(&server)
        .await;

    let s = &client(&server)
        .snapshots(&[DeviceId::new("1")])
        .await
        .unwrap()[0];
    assert_eq!(s.fix, PositionFix::Unknown(5));
    assert!(s.coordinates.is_some());
}

#[tokio::test]
async fn comando_acordar_devolve_id_e_consulta_resultado() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/command/wakenDevice"))
        .and(query_param("terminalNo", "01234567890"))
        .respond_with(ok(json!({
            "successList": [{ "terminalNo": "01234567890", "commandNo": "abc-123" }],
            "failList": []
        })))
        .mount(&server)
        .await;
    Mock::given(path("/api/command/getResult"))
        .and(query_param("commandNo", "abc-123"))
        .respond_with(ok(json!({ "commandNo": "abc-123", "result": "SUCCESS" })))
        .mount(&server)
        .await;

    let c = client(&server);
    let id = c
        .send_command(&DeviceId::new("01234567890"), Command::Wake)
        .await
        .unwrap();
    assert_eq!(id.0, "abc-123");
    assert_eq!(
        c.command_status(&id).await.unwrap(),
        CommandStatus::Succeeded
    );
}

#[tokio::test]
async fn comando_recusado_aparece_como_erro() {
    let server = MockServer::start().await;
    Mock::given(path("/api/command/instantShot"))
        .and(query_param("text", "1,2"))
        .respond_with(ok(json!({
            "successList": [],
            "failList": [{ "terminalNo": "9", "failMsg": "vehicle.not.permission" }]
        })))
        .mount(&server)
        .await;

    let err = client(&server)
        .send_command(
            &DeviceId::new("9"),
            Command::Snapshot {
                channel: 1,
                resolution: 2,
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::CommandRejected { ref reason, .. } if reason == "vehicle.not.permission"),
        "{err:?}"
    );
}

#[tokio::test]
async fn intervalo_vai_como_comando_de_texto_reint() {
    let server = MockServer::start().await;
    Mock::given(path("/api/command/textDownload"))
        .and(query_param("terminalNo", "9"))
        .and(query_param("text", "*reint#1,30,3600*"))
        .respond_with(ok(json!({
            "successList": [{ "terminalNo": "9", "commandNo": "r-1" }],
            "failList": []
        })))
        .expect(1)
        .mount(&server)
        .await;

    let id = client(&server)
        .send_command(
            &DeviceId::new("9"),
            Command::ReportInterval {
                acc_on_secs: 30,
                acc_off_secs: 3600,
            },
        )
        .await
        .unwrap();
    assert_eq!(id.0, "r-1");
}

#[tokio::test]
async fn resultado_com_falha_traz_o_motivo() {
    let server = MockServer::start().await;
    Mock::given(path("/api/command/getResult"))
        .respond_with(ok(
            json!({ "commandNo": "x", "result": "FAIL", "failResult": "timeout" }),
        ))
        .mount(&server)
        .await;

    let status = client(&server)
        .command_status(&CommandId("x".into()))
        .await
        .unwrap();
    assert_eq!(status, CommandStatus::Failed("timeout".into()));
}

#[tokio::test]
async fn resultado_sem_resposta_ainda_fica_pendente() {
    let server = MockServer::start().await;
    Mock::given(path("/api/command/getResult"))
        .respond_with(ok(json!({ "commandNo": "x" })))
        .mount(&server)
        .await;

    let status = client(&server)
        .command_status(&CommandId("x".into()))
        .await
        .unwrap();
    assert_eq!(status, CommandStatus::Pending);
}

#[tokio::test]
async fn token_de_video_vale_cinco_minutos() {
    let server = MockServer::start().await;
    Mock::given(path("/api/video/getAvSdkTempTk"))
        .respond_with(ok(
            json!({ "tempTk": "t0k3n", "createTime": "2026-12-12 17:00:00" }),
        ))
        .mount(&server)
        .await;

    let v = client(&server).video_access().await.unwrap();
    assert_eq!(v.token, "t0k3n");
    assert_eq!(v.valid_for, Duration::from_secs(300));
}
