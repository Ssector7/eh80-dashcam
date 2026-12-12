mod common;

use std::time::Duration;

use chrono::{TimeZone, Utc};
use common::{client, code, ok};
use eh80_camera::Error;
use eh80_camera::bsj::AlarmLimits;
use eh80_camera::domain::{AlarmQuery, AlarmSource, CameraProvider, DeviceId};
use serde_json::json;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer};

fn alarm_types() -> serde_json::Value {
    json!([
        { "label": "Overspeed", "id": 17, "type": 3, "value": "OVERSPEED" },
        { "label": "Forward Collision", "id": 206, "type": 2, "value": "FCW" },
        { "label": "Road Departure", "id": 207, "type": 2, "value": "LDW" },
        { "label": "Fatigue", "id": 231, "type": 4, "value": "FATIGUE" },
        { "label": "Blind Spot", "id": 301, "type": 5, "value": "BSD" }
    ])
}

async fn mock_types(server: &MockServer, times: u64) {
    Mock::given(method("GET"))
        .and(path("/api/alarm/getAlarmType"))
        .and(query_param("type", "0"))
        .respond_with(ok(alarm_types()))
        .expect(times)
        .mount(server)
        .await;
}

fn query(page: u32) -> AlarmQuery {
    AlarmQuery {
        from: Utc.with_ymd_and_hms(2026, 12, 11, 0, 0, 0).unwrap(),
        to: Utc.with_ymd_and_hms(2026, 12, 12, 0, 0, 0).unwrap(),
        source: None,
        active: false,
        page,
        page_size: 10,
    }
}

fn devices() -> Vec<DeviceId> {
    vec![DeviceId::new("01234567890"), DeviceId::new("01234567891")]
}

fn general_body() -> serde_json::Value {
    json!({
        "ids": [17],
        "queryType": 1,
        "queryParams": ["01234567890", "01234567891"],
        "startTime": "2026-12-11 00:00:00",
        "endTime": "2026-12-12 00:00:00",
        "pageNumber": 1,
        "pageSize": 10
    })
}

fn ai_body() -> serde_json::Value {
    json!({
        "ids": [206, 207, 231, 301],
        "queryType": 1,
        "queryParams": ["01234567890", "01234567891"],
        "startTime": "2026-12-11 00:00:00",
        "endTime": "2026-12-12 00:00:00",
        "pageNumber": 1,
        "pageSize": 10
    })
}

fn envelope(data: serde_json::Value, total: i64) -> wiremock::ResponseTemplate {
    wiremock::ResponseTemplate::new(200).set_body_json(
        json!({ "code": 200, "data": data, "msg": "Success", "total": total, "extend": null }),
    )
}

#[tokio::test]
async fn junta_alarmes_comuns_e_eventos_de_ia_do_mais_recente_ao_mais_antigo() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    Mock::given(method("POST"))
        .and(path("/api/alarm/getAlarmInfo"))
        .and(body_json(general_body()))
        .respond_with(envelope(
            json!([
                {
                    "deviceName": "cam", "deviceId": "01234567890", "group": "G",
                    "alarmType": "Overspeed",
                    "startTime": "Fri Dec 11 20:00:00 CST 2026", "endTime": "-",
                    "speed": "60.0", "direction": "30.0", "mileage": "0.0",
                    "lonAndLat": "-46.63,-23.55", "timeOfDuration": "-"
                },
                {
                    "deviceName": "cam", "deviceId": "01234567891",
                    "alarmType": "Overspeed",
                    "startTime": "Fri Dec 11 22:00:00 UTC 2026",
                    "endTime": "Fri Dec 11 22:05:00 UTC 2026",
                    "speed": "-", "direction": "-",
                    "lonAndLat": "0.0,0.0", "timeOfDuration": "5m"
                }
            ]),
            2,
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/alarm/recentlyAdasList"))
        .and(body_json(ai_body()))
        .respond_with(envelope(
            json!([{
                "alarmId": "1717013641667051520", "vehicleId": 96,
                "deviceId": "01234567890", "deviceName": "cam", "group": "G",
                "alarmType": 207, "alarmName": "Road Departure",
                "alarmTime": "2026-12-11 23:00:00",
                "mediaType": null, "aviPath": "", "imagePath": "/img/a.jpg",
                "deviceType": "EH80", "duration": "0s", "driverName": null,
                "speed": "47", "lon": "-46.63", "lat": "-23.55", "data": ""
            }]),
            1,
        ))
        .expect(1)
        .mount(&server)
        .await;

    let page = client(&server).alarms(&devices(), &query(1)).await.unwrap();

    assert_eq!(page.total, Some(3));
    let kinds: Vec<&str> = page.items.iter().map(|a| a.kind.as_str()).collect();
    assert_eq!(kinds, ["Road Departure", "Overspeed", "Overspeed"]);

    let ai = &page.items[0];
    assert_eq!(ai.source, AlarmSource::Ai);
    assert_eq!(ai.id.as_deref(), Some("1717013641667051520"));
    assert_eq!(ai.kind_id, Some(207));
    assert_eq!(ai.time.unwrap().to_rfc3339(), "2026-12-11T23:00:00+00:00");
    assert_eq!(ai.image_url.as_deref(), Some("/img/a.jpg"));
    assert_eq!(ai.video_url, None); // texto vazio vira "sem valor"
    assert_eq!(ai.speed_kmh, Some(47.0));
    assert_eq!(ai.coordinates.unwrap().latitude, -23.55);

    // sem fuso explícito fora de UTC/GMT/CST a hora seria None; aqui UTC vale zero
    let utc = &page.items[1];
    assert_eq!(utc.device_id.as_str(), "01234567891");
    assert_eq!(utc.time.unwrap().to_rfc3339(), "2026-12-11T22:00:00+00:00");
    assert_eq!(
        utc.ended_at.unwrap().to_rfc3339(),
        "2026-12-11T22:05:00+00:00"
    );
    assert_eq!(utc.duration.as_deref(), Some("5m"));
    assert_eq!(utc.speed_kmh, None);
    assert_eq!(utc.coordinates, None); // 0,0 é "sem posição"

    // CST lido como UTC+8: 20:00 vira 12:00 UTC
    let cst = &page.items[2];
    assert_eq!(cst.source, AlarmSource::General);
    assert_eq!(cst.time.unwrap().to_rfc3339(), "2026-12-11T12:00:00+00:00");
    assert_eq!(cst.ended_at, None);
    assert_eq!(cst.heading_deg, Some(30.0));
    assert_eq!(cst.coordinates.unwrap().longitude, -46.63);
}

#[tokio::test]
async fn filtro_de_origem_so_chama_o_endpoint_pedido() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    Mock::given(path("/api/alarm/getAlarmInfo"))
        .respond_with(envelope(json!([]), 0))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(path("/api/alarm/recentlyAdasList"))
        .respond_with(envelope(json!([]), 0))
        .expect(1)
        .mount(&server)
        .await;

    let mut q = query(1);
    q.source = Some(AlarmSource::Ai);
    let page = client(&server).alarms(&devices(), &q).await.unwrap();
    assert!(page.items.is_empty());
    assert_eq!(page.total, Some(0));
}

#[tokio::test]
async fn resposta_sem_dados_vira_pagina_vazia() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    // data nulo e lista vazia, os dois jeitos de "nenhum alarme"
    Mock::given(path("/api/alarm/getAlarmInfo"))
        .respond_with(ok(json!(null)))
        .mount(&server)
        .await;
    Mock::given(path("/api/alarm/recentlyAdasList"))
        .respond_with(envelope(json!([]), 0))
        .mount(&server)
        .await;

    let page = client(&server).alarms(&devices(), &query(1)).await.unwrap();
    assert!(page.items.is_empty());
    assert_eq!(page.total, Some(0));
}

#[tokio::test]
async fn tipos_de_alarme_e_respostas_iguais_ficam_em_cache() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await; // uma vez só, mesmo com duas consultas
    Mock::given(path("/api/alarm/getAlarmInfo"))
        .respond_with(envelope(json!([]), 0))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/api/alarm/recentlyAdasList"))
        .respond_with(envelope(json!([]), 0))
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server);
    c.alarms(&devices(), &query(1)).await.unwrap();
    // mesma consulta, câmeras em outra ordem: ainda é a mesma consulta
    let mut invertidas = devices();
    invertidas.reverse();
    c.alarms(&invertidas, &query(1)).await.unwrap();
}

#[tokio::test]
async fn limite_local_segura_as_chamadas_antes_de_chegar_na_plataforma() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    Mock::given(path("/api/alarm/getAlarmInfo"))
        .respond_with(envelope(json!([]), 0))
        .expect(2) // a terceira consulta não chega aqui
        .mount(&server)
        .await;
    Mock::given(path("/api/alarm/recentlyAdasList"))
        .respond_with(envelope(json!([]), 0))
        .expect(2)
        .mount(&server)
        .await;

    let c = client(&server).with_alarm_limits(AlarmLimits {
        max_calls: 2,
        window: Duration::from_secs(60),
        ..AlarmLimits::default()
    });
    c.alarms(&devices(), &query(1)).await.unwrap();
    c.alarms(&devices(), &query(2)).await.unwrap();
    let err = c.alarms(&devices(), &query(3)).await.unwrap_err();
    match err {
        Error::Throttled { retry_after } => {
            assert!(retry_after > Duration::from_secs(50), "{retry_after:?}");
            assert!(retry_after <= Duration::from_secs(60), "{retry_after:?}");
        }
        other => panic!("esperava Throttled, veio {other:?}"),
    }
    // uma consulta já feita ainda sai do cache, sem gastar chamada
    c.alarms(&devices(), &query(1)).await.unwrap();
}

#[tokio::test]
async fn janela_vencida_libera_novas_chamadas() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    Mock::given(path("/api/alarm/getAlarmInfo"))
        .respond_with(envelope(json!([]), 0))
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(path("/api/alarm/recentlyAdasList"))
        .respond_with(envelope(json!([]), 0))
        .expect(2)
        .mount(&server)
        .await;

    let c = client(&server).with_alarm_limits(AlarmLimits {
        max_calls: 1,
        window: Duration::from_millis(50),
        cache_ttl: Duration::ZERO,
        ..AlarmLimits::default()
    });
    c.alarms(&devices(), &query(1)).await.unwrap();
    assert!(matches!(
        c.alarms(&devices(), &query(1)).await,
        Err(Error::Throttled { .. })
    ));
    tokio::time::sleep(Duration::from_millis(80)).await;
    c.alarms(&devices(), &query(1)).await.unwrap();
}

#[tokio::test]
async fn erros_da_plataforma_nao_entram_no_cache() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    Mock::given(path("/api/alarm/getAlarmInfo"))
        .respond_with(code(400, "device information does not exist"))
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(path("/api/alarm/recentlyAdasList"))
        .respond_with(envelope(json!([]), 0))
        .mount(&server)
        .await;

    let c = client(&server);
    for _ in 0..2 {
        let err = c.alarms(&devices(), &query(1)).await.unwrap_err();
        assert!(matches!(err, Error::BadRequest(_)), "{err:?}");
    }
}

#[tokio::test]
async fn consultas_com_segundos_diferentes_dividem_o_cache() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    Mock::given(path("/api/alarm/getAlarmInfo"))
        .respond_with(envelope(json!([]), 0))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/api/alarm/recentlyAdasList"))
        .respond_with(envelope(json!([]), 0))
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server);
    c.alarms(&devices(), &query(1)).await.unwrap();
    // 37 s depois no mesmo minuto: mesma consulta para o cache
    let mut depois = query(1);
    depois.to += chrono::Duration::seconds(37);
    c.alarms(&devices(), &depois).await.unwrap();
}

#[tokio::test]
async fn consultas_de_minutos_diferentes_nao_dividem_o_cache() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    Mock::given(path("/api/alarm/getAlarmInfo"))
        .respond_with(envelope(json!([]), 0))
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(path("/api/alarm/recentlyAdasList"))
        .respond_with(envelope(json!([]), 0))
        .expect(2)
        .mount(&server)
        .await;

    let c = client(&server);
    c.alarms(&devices(), &query(1)).await.unwrap();
    let mut depois = query(1);
    depois.to += chrono::Duration::minutes(1);
    c.alarms(&devices(), &depois).await.unwrap();
}

fn active_query() -> AlarmQuery {
    AlarmQuery {
        active: true,
        ..query(1)
    }
}

#[tokio::test]
async fn ativos_usam_so_o_recently_list_e_trazem_alarme_em_andamento() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    Mock::given(method("POST"))
        .and(path("/api/alarm/recentlyList"))
        .and(body_json(json!({
            "ids": [17],
            "queryType": 1,
            "queryParams": ["01234567890", "01234567891"],
            "pageNumber": 1,
            "pageSize": 10
        })))
        .respond_with(envelope(
            json!([
                {
                    "deviceName": "cam", "deviceId": "01234567890",
                    "alarmType": "Overspeed",
                    "startTime": "Sat Dec 12 10:00:00 UTC 2026", "endTime": "-",
                    "speed": "80.0", "direction": "10.0",
                    "lonAndLat": "-46.63,-23.55", "timeOfDuration": "-"
                },
                {
                    "deviceName": "cam", "deviceId": "01234567891",
                    "alarmType": "Overspeed",
                    "startTime": "Sat Dec 12 08:00:00 UTC 2026",
                    "endTime": "Sat Dec 12 08:10:00 UTC 2026",
                    "lonAndLat": "-", "timeOfDuration": "10m"
                }
            ]),
            2,
        ))
        .expect(1)
        .mount(&server)
        .await;
    // nenhum dos outros endpoints é chamado
    Mock::given(path("/api/alarm/getAlarmInfo"))
        .respond_with(envelope(json!([]), 0))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(path("/api/alarm/recentlyAdasList"))
        .respond_with(envelope(json!([]), 0))
        .expect(0)
        .mount(&server)
        .await;

    let page = client(&server)
        .alarms(&devices(), &active_query())
        .await
        .unwrap();
    assert_eq!(page.total, Some(2));
    assert_eq!(page.items.len(), 2);
    let ongoing = &page.items[0];
    assert_eq!(ongoing.ended_at, None); // ainda ativo
    assert_eq!(
        ongoing.time.unwrap().to_rfc3339(),
        "2026-12-12T10:00:00+00:00"
    );
    assert!(page.items[1].ended_at.is_some());
}

#[tokio::test]
async fn ativos_ignoram_o_intervalo_no_cache_e_nao_chamam_ia() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    Mock::given(path("/api/alarm/recentlyList"))
        .respond_with(envelope(json!([]), 0))
        .expect(1) // dois intervalos diferentes, uma chamada só
        .mount(&server)
        .await;

    let c = client(&server);
    c.alarms(&devices(), &active_query()).await.unwrap();
    let mut outro = active_query();
    outro.to += chrono::Duration::hours(3);
    outro.from += chrono::Duration::hours(3);
    c.alarms(&devices(), &outro).await.unwrap();
}

#[tokio::test]
async fn ativos_com_origem_ia_nao_chamam_a_plataforma() {
    let server = MockServer::start().await;
    mock_types(&server, 1).await;
    for p in ["recentlyList", "getAlarmInfo", "recentlyAdasList"] {
        Mock::given(path(format!("/api/alarm/{p}")))
            .respond_with(envelope(json!([]), 0))
            .expect(0)
            .mount(&server)
            .await;
    }
    let mut q = active_query();
    q.source = Some(AlarmSource::Ai);
    let page = client(&server).alarms(&devices(), &q).await.unwrap();
    assert!(page.items.is_empty());
}
