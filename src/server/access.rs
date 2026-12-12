//! Permissões: quais câmeras cada usuário pode acessar.
//!
//! Este servidor não guarda essa lista. Ela vem de uma fonte externa (na fase 1,
//! a plataforma BSJ; veja [`crate::bsj::BsjDeviceAccess`]). [`CachedDeviceAccess`]
//! guarda a resposta por pouco tempo, para não consultar a fonte a cada pedido.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::Result;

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

/// Guarda por um tempo a resposta de outra fonte de permissões.
///
/// Erros nunca entram no cache: a próxima chamada tenta de novo.
pub struct CachedDeviceAccess<A> {
    inner: A,
    ttl: Duration,
    cache: Mutex<Cache>,
}

impl<A: DeviceAccess> CachedDeviceAccess<A> {
    /// Com `ttl` zero, nada é guardado.
    pub fn new(inner: A, ttl: Duration) -> Self {
        Self {
            inner,
            ttl,
            cache: Mutex::new(HashMap::new()),
        }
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
}

impl<A: DeviceAccess> DeviceAccess for CachedDeviceAccess<A> {
    fn devices_for<'a>(&'a self, user_id: &'a str) -> BoxFuture<'a, Result<Arc<Vec<String>>>> {
        Box::pin(async move {
            if let Some(devices) = self.cached(user_id) {
                return Ok(devices);
            }
            let devices = self.inner.devices_for(user_id).await?;
            self.store(user_id, Arc::clone(&devices));
            Ok(devices)
        })
    }
}
