mod common;

use common::{client, ok};
use eh80_camera::bsj::AddVehicle;
use serde_json::json;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer};

#[tokio::test]
async fn lista_grupos() {
    let server = MockServer::start().await;
    Mock::given(path("/api/group/list"))
        .respond_with(ok(json!([
            { "groupId": 1, "groupName": "casa", "email": null, "phone": null }
        ])))
        .mount(&server)
        .await;

    let groups = client(&server).groups().await.unwrap();
    assert_eq!(groups[0].group_id, 1);
    assert_eq!(groups[0].group_name, "casa");
}

#[tokio::test]
async fn le_modelos_e_protocolos() {
    let server = MockServer::start().await;
    Mock::given(path("/api/vehicle/getTerminalType"))
        .respond_with(ok(json!([{
            "name": "EH80", "terminalTypeAlias": "EH80", "cameraNum": 1,
            "cameraLine": "[1]", "protocols": [{ "value": "808", "key": 1 }]
        }])))
        .mount(&server)
        .await;

    let types = client(&server).terminal_types().await.unwrap();
    assert_eq!(types[0].name, "EH80");
    assert_eq!(types[0].protocols[0].key, 1);
}

#[tokio::test]
async fn le_tipos_de_objeto_pela_categoria() {
    let server = MockServer::start().await;
    Mock::given(path("/api/vehicle/getDeviceType"))
        .and(query_param("type", "4"))
        .respond_with(ok(json!([{ "id": 300, "en": "Other" }])))
        .mount(&server)
        .await;

    let types = client(&server).object_types(4).await.unwrap();
    assert_eq!(types[0].id, 300);
}

#[tokio::test]
async fn cadastra_dispositivo_com_os_nomes_da_api() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/vehicle/addVehicle"))
        .and(body_json(json!({
            "groupId": 1, "plate": "eh80", "vehicleType": 300,
            "terminalNo": "01234567890", "terminalType": "EH80",
            "cameraNum": 1, "protocol": 1, "plateColor": "yellow",
            "Description": "bancada"
        })))
        .respond_with(ok(json!({
            "vehicleId": 9, "groupId": 1, "plate": "eh80",
            "terminalNo": 2080233472u64, "protocol": 3
        })))
        .expect(1)
        .mount(&server)
        .await;

    let v = client(&server)
        .add_vehicle(&AddVehicle {
            group_id: 1,
            plate: "eh80".into(),
            vehicle_type: 300,
            terminal_no: "01234567890".into(),
            terminal_type: "EH80".into(),
            camera_num: 1,
            protocol: 1,
            plate_color: "yellow".into(),
            sim: None,
            service_code: None,
            description: Some("bancada".into()),
            frame_no: None,
        })
        .await
        .unwrap();

    assert_eq!(v.vehicle_id, 9);
    // número na resposta vira texto
    assert_eq!(v.terminal_no.as_deref(), Some("2080233472"));
    assert!(v.extra.contains_key("protocol"));
}
