//! Estado compartilhado entre as rotas.

use std::sync::Arc;

use super::access::DeviceAccess;
use super::identity::TokenVerifier;
use super::quota::{QuotaConfig, UserQuota};
use crate::domain::CameraProvider;

/// O servidor é genérico no provedor de câmera: a plataforma BSJ na fase 1,
/// um servidor JT808/JT1078 próprio na fase 2. Não guarda dados: usuários e
/// câmeras vêm da fonte de permissões.
pub struct AppState<P> {
    pub provider: Arc<P>,
    pub verifier: Arc<TokenVerifier>,
    pub access: Arc<dyn DeviceAccess>,
    /// Cota de consultas de alertas por usuário.
    pub alarm_quota: Arc<UserQuota>,
}

// Implementação manual: `derive(Clone)` exigiria `P: Clone`.
impl<P> Clone for AppState<P> {
    fn clone(&self) -> Self {
        Self {
            provider: Arc::clone(&self.provider),
            verifier: Arc::clone(&self.verifier),
            access: Arc::clone(&self.access),
            alarm_quota: Arc::clone(&self.alarm_quota),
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
            alarm_quota: Arc::new(UserQuota::new(QuotaConfig::default())),
        }
    }

    /// Troca a cota de alertas por usuário (o padrão são 3 pedidos por minuto).
    pub fn with_alarm_quota(mut self, config: QuotaConfig) -> Self {
        self.alarm_quota = Arc::new(UserQuota::new(config));
        self
    }
}
