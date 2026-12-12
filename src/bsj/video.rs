//! Vídeo: token temporário para o SDK de áudio e vídeo.

use serde::Deserialize;

use super::BsjClient;
use crate::Result;

/// `data` de `GET /video/getAvSdkTempTk`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempToken {
    pub temp_tk: String,
    pub create_time: Option<String>,
}

impl BsjClient {
    /// Token temporário (5 minutos) para o SDK de áudio e vídeo.
    ///
    /// Use este token no player, nunca a chave da API.
    pub async fn av_sdk_temp_token(&self) -> Result<TempToken> {
        self.get("/video/getAvSdkTempTk", &[]).await
    }
}
