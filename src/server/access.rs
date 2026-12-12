//! Permissões: quais câmeras cada usuário pode acessar.
//!
//! Este servidor não guarda essa lista. Ela vem da aplicação original, que é
//! quem cadastra usuários e câmeras. [`HttpDeviceAccess`] pergunta a ela e
//! guarda a resposta por pouco tempo, para não consultá-la a cada requisição.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::{StatusCode, Url};
use serde::Deserialize;

use super::config::AccessConfig;
use crate::{Error, Result};

/// ID de câmera aceito: 1 a 32 caracteres ASCII alfanuméricos.
///
/// Importante porque o ID vai para a plataforma em listas separadas por
/// vírgula; um ID com vírgula consultaria outras câmeras.
pub fn is_valid_device_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Fonte das permissões de câmera de cada usuário.
pub trait DeviceAccess: Send + Sync {
    /// IDs das câmeras que o usuário pode acessar, em ordem estável.
    fn devices_for<'a>(&'a self, user_id: &'a str) -> BoxFuture<'a, Result<Arc<Vec<String>>>>;
}

/// Limite de entradas no cache, para não crescer sem fim.
const MAX_CACHED_USERS: usize = 10_000;

/// Cache por usuário: quando foi guardado e a lista de câmeras.
type Cache = HashMap<String, (Instant, Arc<Vec<String>>)>;

/// Consulta a aplicação original por HTTP.
///
/// Contrato: `GET {ACCESS_API_URL}/users/{id}/devices` responde
/// `{ "devices": ["id1", "id2"] }`. Usuário desconhecido (404) conta como sem
/// câmeras. Se `ACCESS_API_KEY` existir, vai em `Authorization: Bearer`.
pub struct HttpDeviceAccess {
    client: reqwest::Client,
    base_url: Url,
    api_key: Option<String>,
    ttl: Duration,
    cache: Mutex<Cache>,
}

#[derive(Deserialize)]
struct DevicesResponse {
    devices: Vec<String>,
}

impl HttpDeviceAccess {
    pub fn new(config: &AccessConfig) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()?;
        Ok(Self {
            client,
            base_url: config.url.clone(),
            api_key: config.api_key.clone(),
            ttl: config.cache_ttl,
            cache: Mutex::new(HashMap::new()),
        })
    }

    fn url_for(&self, user_id: &str) -> Result<Url> {
        let mut url = self.base_url.clone();
        url.path_segments_mut()
            .map_err(|()| Error::Config("ACCESS_API_URL não pode ser usada como base".into()))?
            .pop_if_empty()
            .push("users")
            .push(user_id) // o ID vai codificado: não abre outro caminho
            .push("devices");
        Ok(url)
    }

    fn cached(&self, user_id: &str) -> Option<Arc<Vec<String>>> {
        let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache
            .get(user_id)
            .filter(|(at, _)| at.elapsed() < self.ttl)
            .map(|(_, devices)| Arc::clone(devices))
    }

    fn store(&self, user_id: &str, devices: Arc<Vec<String>>) {
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() >= MAX_CACHED_USERS {
            cache.retain(|_, (at, _)| at.elapsed() < self.ttl);
            if cache.len() >= MAX_CACHED_USERS {
                cache.clear();
            }
        }
        cache.insert(user_id.to_owned(), (Instant::now(), devices));
    }

    async fn fetch(&self, user_id: &str) -> Result<Arc<Vec<String>>> {
        let mut request = self.client.get(self.url_for(user_id)?);
        if let Some(key) = &self.api_key {
            request = request.bearer_auth(key);
        }
        let response = request
            .send()
            .await
            .map_err(|e| Error::Access(format!("falha de rede: {}", e.without_url())))?;

        match response.status() {
            StatusCode::NOT_FOUND => Ok(Arc::new(Vec::new())),
            status if status.is_success() => {
                let body: DevicesResponse = response.json().await.map_err(|e| {
                    Error::Access(format!("resposta ilegível: {}", e.without_url()))
                })?;
                let mut devices: Vec<String> = body
                    .devices
                    .into_iter()
                    .filter(|id| {
                        let ok = is_valid_device_id(id);
                        if !ok {
                            tracing::warn!("ID de câmera inválido ignorado na lista de permissões");
                        }
                        ok
                    })
                    .collect();
                devices.sort();
                devices.dedup();
                Ok(Arc::new(devices))
            }
            status => Err(Error::Access(format!("a aplicação respondeu {status}"))),
        }
    }
}

impl DeviceAccess for HttpDeviceAccess {
    fn devices_for<'a>(&'a self, user_id: &'a str) -> BoxFuture<'a, Result<Arc<Vec<String>>>> {
        Box::pin(async move {
            if let Some(devices) = self.cached(user_id) {
                return Ok(devices);
            }
            let devices = self.fetch(user_id).await?;
            self.store(user_id, Arc::clone(&devices));
            Ok(devices)
        })
    }
}
