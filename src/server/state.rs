//! Estado compartilhado entre as rotas.

use std::sync::Arc;

use super::access::DeviceAccess;
use super::identity::TokenVerifier;
use crate::domain::CameraProvider;

/// O servidor é genérico no provedor de câmera: a plataforma BSJ na fase 1,
/// um servidor JT808/JT1078 próprio na fase 2. Não guarda dados: usuários e
/// câmeras vêm da fonte de permissões.
pub struct AppState<P> {
    pub provider: Arc<P>,
    pub verifier: Arc<TokenVerifier>,
    pub access: Arc<dyn DeviceAccess>,
}

// Implementação manual: `derive(Clone)` exigiria `P: Clone`.
impl<P> Clone for AppState<P> {
    fn clone(&self) -> Self {
        Self {
            provider: Arc::clone(&self.provider),
            verifier: Arc::clone(&self.verifier),
            access: Arc::clone(&self.access),
        }
    }
}

impl<P: CameraProvider + 'static> AppState<P> {
    pub fn new(
        provider: Arc<P>,
        verifier: TokenVerifier,
        access: impl DeviceAccess + 'static,
    ) -> Self {
        Self {
            provider,
            verifier: Arc::new(verifier),
            access: Arc::new(access),
        }
    }
}
