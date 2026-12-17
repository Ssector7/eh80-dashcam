//! Servidor da API do EH80.
//!
//! ```text
//! eh80-camera [serve]     sobe o servidor
//! ```
//!
//! Não há comando nem rota para cadastrar usuários ou câmeras: isso fica na
//! plataforma do fornecedor (BSJ). Veja `docs/server.md` para a configuração.

use std::process::ExitCode;

use eh80_camera::Error;
use std::sync::Arc;

use eh80_camera::bsj::{BsjAuthenticator, BsjClient, BsjDeviceAccess};
use eh80_camera::server::access::CachedDeviceAccess;
use eh80_camera::server::identity::TokenVerifier;
use eh80_camera::server::login::{LoginService, TokenIssuer};
use eh80_camera::server::quota::QuotaConfig;
use eh80_camera::server::{self, AppState, ServerConfig};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] | ["serve"] => serve().await,
        _ => {
            eprintln!("uso: eh80-camera [serve]");
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> Result<(), Error> {
    let cfg = ServerConfig::from_env()?;
    let provider = Arc::new(BsjClient::from_env()?);
    let verifier = TokenVerifier::new(&cfg.auth)?;
    let authenticator = BsjAuthenticator::new(Arc::clone(&provider));
    let access = CachedDeviceAccess::new(
        BsjDeviceAccess::new(Arc::clone(&provider)),
        cfg.access_cache_ttl,
    );
    let login = match &cfg.login {
        Some(login_cfg) => {
            let issuer = TokenIssuer::new(
                &cfg.auth,
                login_cfg.signing_key.as_deref(),
                login_cfg.token_ttl,
            )?
            .with_refresh_ttl(login_cfg.refresh_ttl);
            // Falha já na partida se a chave de assinatura não combina com a de verificação.
            let probe = issuer.issue("0")?;
            let refresh_probe = issuer.issue_refresh("0")?;
            if verifier.verify(&probe).as_deref() != Some("0")
                || verifier.verify_refresh(&refresh_probe).as_deref() != Some("0")
            {
                return Err(Error::Config(
                    "a chave de assinatura não combina com AUTH_JWT_KEY: os tokens emitidos não passariam na validação".into(),
                ));
            }
            Some(LoginService::new(authenticator, issuer))
        }
        None => None,
    };
    let state = AppState::new(provider, verifier, access)
        .with_alarm_quota(QuotaConfig {
            max_requests: cfg.alarm_user_limit_per_min,
            ..QuotaConfig::default()
        })
        .with_video_limits(
            cfg.video_sessions_per_day,
            std::time::Duration::from_secs(cfg.video_max_session_secs),
        )
        .with_cors(cfg.cors_allowed_origins.clone());
    let state = match login {
        Some(login) => state.with_login(login),
        None => state,
    };
    server::serve(state, cfg.bind_addr).await
}
