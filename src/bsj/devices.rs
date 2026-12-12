//! Dispositivos, modelos, tipos de objeto e grupos.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::BsjClient;
use super::serde_util::opt_string_or_number;
use crate::Result;

/// Item de `GET /vehicle/getTerminalType`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalType {
    pub name: String,
    pub terminal_type_alias: Option<String>,
    pub camera_line: Option<String>,
    pub camera_num: Option<i64>,
    #[serde(default)]
    pub protocols: Vec<Protocol>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Protocol {
    pub value: String,
    pub key: i64,
}

/// Item de `GET /vehicle/getDeviceType`.
#[derive(Debug, Clone, Deserialize)]
pub struct ObjectType {
    pub id: i64,
    pub en: Option<String>,
}

/// Item de `GET /group/list`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub group_id: i64,
    pub group_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
}

/// Corpo de `POST /vehicle/addVehicle`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddVehicle {
    pub group_id: i64,
    pub plate: String,
    pub vehicle_type: i64,
    pub terminal_no: String,
    pub terminal_type: String,
    pub camera_num: i64,
    /// 1 = 808, 2 = GT06, 3 = V3, 4 = WEAR, 5 = Teltonika, 6 = JIMI.
    pub protocol: i64,
    pub plate_color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sim: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_code: Option<String>,
    #[serde(rename = "Description", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_no: Option<String>,
}

/// `data` de `POST /vehicle/addVehicle`.
///
/// Só os campos usados são tipados. O restante fica em `extra`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vehicle {
    pub vehicle_id: i64,
    pub group_id: Option<i64>,
    pub plate: Option<String>,
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub terminal_no: Option<String>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

impl BsjClient {
    /// Modelos de dispositivo e protocolos suportados.
    pub async fn terminal_types(&self) -> Result<Vec<TerminalType>> {
        self.get("/vehicle/getTerminalType", &[]).await
    }

    /// Tipos de objeto. `category`: 0 todos, 1 carro, 2 pessoa, 3 pet, 4 outros.
    pub async fn object_types(&self, category: u8) -> Result<Vec<ObjectType>> {
        self.get("/vehicle/getDeviceType", &[("type", category.to_string())])
            .await
    }

    /// Grupos do usuário atual.
    pub async fn groups(&self) -> Result<Vec<Group>> {
        self.get("/group/list", &[]).await
    }

    /// Cadastra um dispositivo.
    pub async fn add_vehicle(&self, vehicle: &AddVehicle) -> Result<Vehicle> {
        self.post("/vehicle/addVehicle", vehicle).await
    }
}

/// Item de `GET /vehicle/getChildVehicle`: um dispositivo do usuário ou de um
/// subusuário dele. Só os campos usados são tipados.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildVehicle {
    pub vehicle_id: i64,
    pub plate: Option<String>,
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub terminal_no: Option<String>,
}

impl BsjClient {
    /// Dispositivos de um usuário e dos subusuários dele.
    ///
    /// Com a chave de uma conta principal, `user_id` pode ser qualquer usuário
    /// abaixo dela. Usuário fora da árvore dá `Error::Unauthorized` (401).
    pub async fn child_vehicles(&self, user_id: i64) -> Result<Vec<ChildVehicle>> {
        self.get(
            "/vehicle/getChildVehicle",
            &[("userId", user_id.to_string())],
        )
        .await
    }
}
