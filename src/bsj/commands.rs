//! Comandos enviados ao dispositivo e seus resultados.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use super::BsjClient;
use super::serde_util::string_or_number;
use crate::Result;

/// `data` dos comandos (`wakenDevice`, `instantShot` e outros).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandDispatch {
    #[serde(default)]
    pub success_list: Vec<DispatchOk>,
    /// Itens podem ser texto ou objeto com `terminalNo` e `failMsg`.
    #[serde(default)]
    pub fail_list: Vec<Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DispatchOk {
    #[serde(deserialize_with = "string_or_number")]
    pub terminal_no: String,
    pub command_no: Option<String>,
}

/// `data` de `GET /command/getResult`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult {
    pub command_no: Option<String>,
    /// `SUCCESS` ou `FAIL`.
    pub result: Option<String>,
    pub fail_result: Option<Value>,
    pub result_response: Option<Value>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

impl BsjClient {
    /// Acorda os dispositivos (modo AOV).
    pub async fn wake_device(&self, device_ids: &[&str]) -> Result<CommandDispatch> {
        self.get(
            "/command/wakenDevice",
            &[("terminalNo", device_ids.join(","))],
        )
        .await
    }

    /// Tira uma foto agora. `channel` de 0 a 16, `resolution` de 1 a 8.
    pub async fn instant_shot(
        &self,
        device_ids: &[&str],
        channel: u8,
        resolution: u8,
    ) -> Result<CommandDispatch> {
        self.get(
            "/command/instantShot",
            &[
                ("terminalNo", device_ids.join(",")),
                ("text", format!("{channel},{resolution}")),
            ],
        )
        .await
    }

    /// Envia um comando de texto ao dispositivo (`GET /command/textDownload`).
    pub async fn text_command(&self, device_ids: &[&str], text: &str) -> Result<CommandDispatch> {
        self.get(
            "/command/textDownload",
            &[
                ("terminalNo", device_ids.join(",")),
                ("text", text.to_owned()),
            ],
        )
        .await
    }

    /// Intervalo de envio de posição pelo comando de texto
    /// `*reint#1,<ligado>,<desligado>*`, indicado pelo suporte da BSJ.
    /// O `1` é o link TCP1, onde fica a plataforma.
    pub async fn report_interval(
        &self,
        device_ids: &[&str],
        acc_on_secs: u32,
        acc_off_secs: u32,
    ) -> Result<CommandDispatch> {
        // O suporte da BSJ avisou que o comando precisa vir entre asteriscos.
        self.text_command(
            device_ids,
            &format!("*reint#1,{acc_on_secs},{acc_off_secs}*"),
        )
        .await
    }

    /// Resultado de um comando enviado antes.
    pub async fn command_result(&self, command_no: &str) -> Result<CommandResult> {
        self.get(
            "/command/getResult",
            &[("commandNo", command_no.to_owned())],
        )
        .await
    }
}
