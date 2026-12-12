#![allow(dead_code)]

use std::time::Duration;

use eh80_camera::bsj::{BsjClient, RetryPolicy};
use serde_json::{Value, json};
use wiremock::{MockServer, ResponseTemplate};

pub const KEY: &str = "chave-de-teste";

/// Cliente apontando para o servidor simulado, com repetição rápida.
pub fn client(server: &MockServer) -> BsjClient {
    BsjClient::with_options(
        &format!("{}/api", server.uri()),
        KEY,
        "pt",
        RetryPolicy {
            max_retries: 2,
            base_delay: Duration::from_millis(1),
        },
    )
    .unwrap()
}

/// Resposta de sucesso no envelope da plataforma.
pub fn ok(data: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "code": 200, "data": data, "msg": "Success", "total": null, "extend": null
    }))
}

/// Resposta HTTP 200 com um código de erro no envelope.
pub fn code(code: i64, msg: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({ "code": code, "msg": msg }))
}
