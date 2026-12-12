//! Estado compartilhado entre as rotas.

use std::sync::Arc;

use super::auth::Jwt;
use super::db::Db;
use crate::domain::CameraProvider;

/// O servidor é genérico no provedor de câmera: a plataforma BSJ na fase 1,
/// um servidor JT808/JT1078 próprio na fase 2.
pub struct AppState<P> {
    pub provider: Arc<P>,
    pub db: Db,
    pub jwt: Arc<Jwt>,
    /// Hash de uma senha qualquer, usado para gastar o mesmo tempo quando o
    /// usuário não existe (evita descobrir usuários pelo tempo de resposta).
    pub dummy_hash: Arc<String>,
}

// Implementação manual: `derive(Clone)` exigiria `P: Clone`.
impl<P> Clone for AppState<P> {
    fn clone(&self) -> Self {
        Self {
            provider: Arc::clone(&self.provider),
            db: self.db.clone(),
            jwt: Arc::clone(&self.jwt),
            dummy_hash: Arc::clone(&self.dummy_hash),
        }
    }
}

impl<P: CameraProvider + 'static> AppState<P> {
    pub fn new(provider: P, db: Db, jwt: Jwt) -> crate::Result<Self> {
        Ok(Self {
            provider: Arc::new(provider),
            db,
            jwt: Arc::new(jwt),
            dummy_hash: Arc::new(super::auth::hash_password("senha-descartavel-para-tempo")?),
        })
    }
}
