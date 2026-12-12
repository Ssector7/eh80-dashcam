//! Localização e estado em tempo real.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::BsjClient;
use super::serde_util::opt_string_or_number;
use crate::Result;

/// `data` de `POST /monitor/getRealTimeInfo`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RealTimeInfo {
    pub request_time: Option<String>,
    pub online_num: Option<i64>,
    pub offline_num: Option<i64>,
    #[serde(default)]
    pub list: Vec<RealTimeDevice>,
}

/// Um dispositivo da resposta de tempo real.
///
/// Só os campos usados são tipados. O restante fica em `extra`, para que um
/// campo com tipo inesperado não quebre a resposta inteira.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RealTimeDevice {
    pub vehicle_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub terminal_no: Option<String>,
    pub plate: Option<String>,
    /// 0 offline, 1 em movimento, 2 parado, 3 nunca online, 4 expirado, 5 ocioso.
    pub vehicle_state: Option<i64>,
    pub lon: Option<f64>,
    pub lat: Option<f64>,
    pub speed: Option<f64>,
    pub direct: Option<f64>,
    pub high: Option<f64>,
    /// 0 sem posição, 1 GPS, 2 Wi-Fi, 3 várias torres, 4 uma torre.
    pub pos_state: Option<i64>,
    /// Hora do dispositivo, `yyyy-MM-dd HH:mm:ss` em UTC.
    pub dev_time: Option<String>,
    /// 0 desconhecido, 1 ruim, 2 bom, 3 excelente.
    pub gsm_sin_mode: Option<i64>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

impl BsjClient {
    /// Posição e estado em tempo real, por Device ID.
    pub async fn real_time_info(&self, device_ids: &[&str]) -> Result<RealTimeInfo> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            query_type: &'a str,
            query_params: &'a [&'a str],
        }
        self.post(
            "/monitor/getRealTimeInfo",
            &Body {
                query_type: "1",
                query_params: device_ids,
            },
        )
        .await
    }
}
