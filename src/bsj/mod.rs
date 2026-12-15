//! Cliente da API da plataforma BSJ (`https://y.gpstracktech.com/api`).
//!
//! Documentação: <https://y.gpstracktech.com/api-docs/index.html>
//!
//! - Este módulo: cliente HTTP base (cabeçalhos, repetição no 503, erros tipados).
//! - `devices`, `monitor`, `commands`, `video`: um módulo por área da API.
//! - `provider`: implementa [`crate::domain::CameraProvider`].

mod access;
mod alarms;
mod commands;
mod devices;
mod login;
mod monitor;
mod provider;
mod serde_util;
mod video;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use chrono::FixedOffset;
use reqwest::header::{HeaderMap, HeaderValue};
use reqwest::{Method, RequestBuilder, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Error, Result};

pub use access::BsjDeviceAccess;
pub use alarms::*;
pub use commands::*;
pub use devices::*;
pub use login::BsjAuthenticator;
pub use monitor::*;
pub use video::*;

/// Variável de ambiente com a chave da API.
pub const ENV_API_KEY: &str = "BSJ_API_KEY";
/// Variável de ambiente opcional para trocar o endereço da API.
pub const ENV_BASE_URL: &str = "BSJ_BASE_URL";
/// Variável de ambiente opcional com o fuso configurado nas câmeras (`-03:00`).
pub const ENV_DEVICE_UTC_OFFSET: &str = "BSJ_DEVICE_UTC_OFFSET";
/// Fuso das câmeras quando `BSJ_DEVICE_UTC_OFFSET` não é informada: Brasília.
pub const DEFAULT_DEVICE_UTC_OFFSET: &str = "-03:00";

/// Envelope de toda resposta da plataforma.
#[derive(Debug, serde::Deserialize)]
pub struct ApiResponse<T> {
    pub code: i64,
    pub data: Option<T>,
    pub msg: Option<String>,
    pub total: Option<i64>,
}

/// Política de repetição para o código 503 (limite de requisições).
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub max_retries: u32,
    /// Espera inicial. Dobra a cada tentativa.
    pub base_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: 3,
            base_delay: Duration::from_secs(1),
        }
    }
}

/// Cliente da plataforma BSJ.
#[derive(Clone)]
pub struct BsjClient {
    http: reqwest::Client,
    base_url: String,
    retry: RetryPolicy,
    /// Fuso configurado nas câmeras. A plataforma repassa a hora que a câmera
    /// informa (`devTime`, horários de alarme) sem fuso e sem converter.
    device_offset: FixedOffset,
    /// Limitador, cache e tipos de alarme. Compartilhado entre os clones.
    alarms: Arc<alarms::AlarmGate>,
}

impl fmt::Debug for BsjClient {
    // Não mostra a chave da API.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BsjClient")
            .field("base_url", &self.base_url)
            .field("retry", &self.retry)
            .field("device_offset", &self.device_offset)
            .finish_non_exhaustive()
    }
}

impl BsjClient {
    pub const DEFAULT_BASE_URL: &'static str = "https://y.gpstracktech.com/api";

    /// Cria o cliente com a chave informada, em inglês (`Accept-Language: en`).
    pub fn new(api_key: &str) -> Result<Self> {
        Self::with_options(
            Self::DEFAULT_BASE_URL,
            api_key,
            "en",
            RetryPolicy::default(),
        )
    }

    /// Lê `BSJ_API_KEY` (obrigatória), `BSJ_BASE_URL` e `BSJ_DEVICE_UTC_OFFSET`
    /// (opcionais; o fuso padrão é o de Brasília).
    pub fn from_env() -> Result<Self> {
        let key = std::env::var(ENV_API_KEY).map_err(|_| Error::MissingEnv(ENV_API_KEY))?;
        let base = std::env::var(ENV_BASE_URL).unwrap_or_else(|_| Self::DEFAULT_BASE_URL.into());
        let offset = std::env::var(ENV_DEVICE_UTC_OFFSET)
            .unwrap_or_else(|_| DEFAULT_DEVICE_UTC_OFFSET.into());
        let offset = parse_utc_offset(&offset)?;
        Ok(
            Self::with_options(&base, &key, "en", RetryPolicy::default())?
                .with_device_offset(offset),
        )
    }

    pub fn with_options(
        base_url: &str,
        api_key: &str,
        language: &str,
        retry: RetryPolicy,
    ) -> Result<Self> {
        let mut headers = HeaderMap::new();
        let mut key = HeaderValue::from_str(api_key).map_err(|_| {
            Error::InvalidKey("a chave contém caracteres inválidos para um cabeçalho".into())
        })?;
        key.set_sensitive(true);
        headers.insert("key", key);
        headers.insert("version", HeaderValue::from_static("1.0"));
        headers.insert(
            "Accept-Language",
            HeaderValue::from_str(language)
                .map_err(|_| Error::BadRequest("idioma inválido".into()))?,
        );

        let http = reqwest::Client::builder()
            .default_headers(headers)
            .timeout(Duration::from_secs(30))
            .build()?;

        Ok(Self {
            http,
            base_url: base_url.trim_end_matches('/').to_owned(),
            retry,
            device_offset: FixedOffset::east_opt(0).expect("UTC é um fuso válido"),
            alarms: Arc::new(alarms::AlarmGate::new(AlarmLimits::default())),
        })
    }

    /// Troca o fuso das câmeras. O padrão de `new` e `with_options` é UTC, como
    /// diz a documentação da plataforma; `from_env` usa o de Brasília.
    pub fn with_device_offset(mut self, offset: FixedOffset) -> Self {
        self.device_offset = offset;
        self
    }

    /// Fuso configurado nas câmeras.
    pub fn device_offset(&self) -> FixedOffset {
        self.device_offset
    }

    /// Troca os limites de chamadas dos alertas (o padrão segue a plataforma).
    pub fn with_alarm_limits(mut self, limits: AlarmLimits) -> Self {
        self.alarms = Arc::new(alarms::AlarmGate::new(limits));
        self
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{}", self.base_url, path))
    }

    /// Envia a requisição, repete em 503 e converte os códigos de erro.
    async fn execute<T: DeserializeOwned>(
        &self,
        build: impl Fn() -> RequestBuilder,
    ) -> Result<(Option<T>, Option<i64>)> {
        let mut attempt = 0;
        loop {
            let resp = build().send().await?;
            let status = resp.status();

            let outcome = if status == StatusCode::SERVICE_UNAVAILABLE {
                Err(Error::RateLimited("HTTP 503".into()))
            } else {
                let body: ApiResponse<T> = resp.json().await?;
                tracing::debug!(code = body.code, "resposta da plataforma");
                into_result(body)
            };

            match outcome {
                Err(Error::RateLimited(_)) if attempt < self.retry.max_retries => {
                    let wait = self.retry.base_delay * 2u32.pow(attempt);
                    tracing::warn!(
                        attempt = attempt + 1,
                        ?wait,
                        "limite de requisições, repetindo"
                    );
                    tokio::time::sleep(wait).await;
                    attempt += 1;
                }
                other => return other,
            }
        }
    }

    /// GET genérico. Útil para endpoints que ainda não têm método próprio.
    pub async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T> {
        self.execute(|| self.request(Method::GET, path).query(query))
            .await?
            .0
            .ok_or(Error::EmptyData)
    }

    /// POST genérico com corpo JSON.
    pub async fn post<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        self.execute(|| self.request(Method::POST, path).json(body))
            .await?
            .0
            .ok_or(Error::EmptyData)
    }

    /// POST de uma lista paginada: devolve os itens e o `total` do envelope.
    /// `data` ausente ou nulo conta como lista vazia.
    pub async fn post_list<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<(Vec<T>, Option<i64>)> {
        let (data, total) = self
            .execute::<Vec<T>>(|| self.request(Method::POST, path).json(body))
            .await?;
        Ok((data.unwrap_or_default(), total))
    }
}

/// Converte o código do envelope em `Result`.
fn into_result<T>(body: ApiResponse<T>) -> Result<(Option<T>, Option<i64>)> {
    let msg = body.msg.unwrap_or_default();
    match body.code {
        200 => Ok((body.data, body.total)),
        400 => Err(Error::BadRequest(msg)),
        401 => Err(Error::Unauthorized(msg)),
        503 => Err(Error::RateLimited(msg)),
        504 => Err(Error::InvalidKey(msg)),
        505 => Err(Error::PlatformTimeout(msg)),
        code => Err(Error::Platform { code, msg }),
    }
}

/// Lê um fuso no formato `±HH:MM` (por exemplo `-03:00`).
pub fn parse_utc_offset(s: &str) -> Result<FixedOffset> {
    s.trim().parse().map_err(|_| {
        Error::Config(format!(
            "{ENV_DEVICE_UTC_OFFSET} inválido: {s:?} (use o formato ±HH:MM, por exemplo -03:00)"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_fuso_das_cameras() {
        assert_eq!(
            parse_utc_offset("-03:00").unwrap().local_minus_utc(),
            -3 * 3600
        );
        assert_eq!(parse_utc_offset("+00:00").unwrap().local_minus_utc(), 0);
        assert_eq!(
            parse_utc_offset(" +05:30 ").unwrap().local_minus_utc(),
            19800
        );
        for s in ["", "-3", "brasilia", "-25:00"] {
            assert!(parse_utc_offset(s).is_err(), "{s}");
        }
    }
}
