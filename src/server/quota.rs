//! Cota de consultas por usuário.
//!
//! A BSJ limita os alertas por chave, e o servidor usa uma chave só. Sem uma
//! cota por usuário, quem consulta sem parar gasta o limite de todos. A cota
//! conta pedidos do usuário (mesmo os atendidos pelo cache), numa janela
//! deslizante.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Acima deste número de usuários no mapa, os que já saíram da janela são removidos.
const PRUNE_THRESHOLD: usize = 1024;

#[derive(Debug, Clone, Copy)]
pub struct QuotaConfig {
    /// Pedidos por janela, por usuário. `0` desliga a cota.
    pub max_requests: u32,
    pub window: Duration,
}

impl Default for QuotaConfig {
    fn default() -> Self {
        Self {
            max_requests: 3,
            window: Duration::from_secs(60),
        }
    }
}

pub struct UserQuota {
    config: QuotaConfig,
    hits: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl UserQuota {
    pub fn new(config: QuotaConfig) -> Self {
        Self {
            config,
            hits: Mutex::default(),
        }
    }

    /// Registra um pedido do usuário, ou diz quanto falta para ele poder pedir.
    pub fn check(&self, user: &str) -> Result<(), Duration> {
        if self.config.max_requests == 0 {
            return Ok(());
        }
        let now = Instant::now();
        let window = self.config.window;
        let mut hits = lock(&self.hits);
        if hits.len() >= PRUNE_THRESHOLD {
            hits.retain(|_, q| q.back().is_some_and(|t| now.duration_since(*t) < window));
        }
        let queue = hits.entry(user.to_owned()).or_default();
        while queue
            .front()
            .is_some_and(|t| now.duration_since(*t) >= window)
        {
            queue.pop_front();
        }
        if queue.len() >= self.config.max_requests as usize {
            let oldest = *queue.front().expect("fila cheia não é vazia");
            return Err(window.saturating_sub(now.duration_since(oldest)));
        }
        queue.push_back(now);
        Ok(())
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
