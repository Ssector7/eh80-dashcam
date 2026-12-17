//! Estado compartilhado entre as rotas.

use std::sync::Arc;
use std::time::Duration;

use super::access::DeviceAccess;
use super::config::{DEFAULT_VIDEO_MAX_SESSION_SECS, DEFAULT_VIDEO_SESSIONS_PER_DAY};
use super::identity::TokenVerifier;
use super::login::LoginService;
use super::quota::{QuotaConfig, UserQuota};
use crate::domain::CameraProvider;

fn video_quota(sessions_per_day: u32) -> QuotaConfig {
    QuotaConfig {
        max_requests: sessions_per_day,
        window: Duration::from_secs(24 * 3600),
    }
}

/// O servidor é genérico no provedor de câmera: a plataforma BSJ na fase 1,
/// um servidor JT808/JT1078 próprio na fase 2. Não guarda dados: usuários e
/// câmeras vêm da fonte de permissões.
pub struct AppState<P> {
    pub provider: Arc<P>,
    pub verifier: Arc<TokenVerifier>,
    pub access: Arc<dyn DeviceAccess>,
    /// Cota de consultas de alertas por usuário.
    pub alarm_quota: Arc<UserQuota>,
    /// Cota de sessões de vídeo por usuário, numa janela de 24 h (#22).
    pub video_quota: Arc<UserQuota>,
    /// Duração máxima de uma sessão de vídeo, informada ao app.
    pub video_max_session: Duration,
    /// `None` com o login desligado (o padrão).
    pub login: Option<Arc<LoginService>>,
    /// Origens aceitas pelo CORS. Vazio (o padrão) desliga o CORS.
    pub cors_allowed_origins: Arc<[String]>,
}

// Implementação manual: `derive(Clone)` exigiria `P: Clone`.
impl<P> Clone for AppState<P> {
    fn clone(&self) -> Self {
        Self {
            provider: Arc::clone(&self.provider),
            verifier: Arc::clone(&self.verifier),
            access: Arc::clone(&self.access),
            alarm_quota: Arc::clone(&self.alarm_quota),
            video_quota: Arc::clone(&self.video_quota),
            video_max_session: self.video_max_session,
            login: self.login.clone(),
            cors_allowed_origins: Arc::clone(&self.cors_allowed_origins),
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
            video_quota: Arc::new(UserQuota::new(video_quota(DEFAULT_VIDEO_SESSIONS_PER_DAY))),
            video_max_session: Duration::from_secs(DEFAULT_VIDEO_MAX_SESSION_SECS),
            login: None,
            cors_allowed_origins: Arc::from([]),
        }
    }

    /// Liga `POST /api/v1/auth/login` e `POST /api/v1/auth/refresh`.
    pub fn with_login(mut self, login: LoginService) -> Self {
        self.login = Some(Arc::new(login));
        self
    }

    /// Troca a cota de alertas por usuário (o padrão são 3 pedidos por minuto).
    pub fn with_alarm_quota(mut self, config: QuotaConfig) -> Self {
        self.alarm_quota = Arc::new(UserQuota::new(config));
        self
    }

    /// Troca os limites de vídeo: sessões por usuário a cada 24 h (`0` desliga)
    /// e duração máxima de cada sessão.
    pub fn with_video_limits(mut self, sessions_per_day: u32, max_session: Duration) -> Self {
        self.video_quota = Arc::new(UserQuota::new(video_quota(sessions_per_day)));
        self.video_max_session = max_session;
        self
    }

    /// Liga o CORS para estas origens (`https://host[:porta]`), para a versão web.
    pub fn with_cors(mut self, origins: Vec<String>) -> Self {
        self.cors_allowed_origins = origins.into();
        self
    }
}
