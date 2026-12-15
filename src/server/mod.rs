//! Servidor HTTP do projeto (API pública para o app mobile e a web).
//!
//! O servidor é genérico em [`crate::domain::CameraProvider`], então não sabe
//! se os dados vêm da plataforma BSJ ou de um servidor JT808 próprio.

pub mod access;
pub mod config;
pub mod dto;
pub mod error;
pub mod identity;
pub mod login;
pub mod quota;
mod routes;
pub mod state;

use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::set_header::SetResponseHeaderLayer;

pub use config::ServerConfig;
pub use state::AppState;

use crate::domain::CameraProvider;
use error::ApiError;

/// Maior corpo de requisição aceito. Os corpos da API têm poucas centenas de bytes.
pub const MAX_BODY_BYTES: usize = 16 * 1024;

/// Cabeçalhos de segurança de toda resposta. A API só devolve JSON, então
/// nada dela deve ser interpretado como página, embutido em outro site ou
/// guardado em cache. O HSTS fica no proxy com HTTPS (veja `docs/server.md`).
const SECURITY_HEADERS: [(HeaderName, &str); 5] = [
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::X_FRAME_OPTIONS, "DENY"),
    (
        header::CONTENT_SECURITY_POLICY,
        "default-src 'none'; frame-ancestors 'none'",
    ),
    (header::REFERRER_POLICY, "no-referrer"),
    (header::CACHE_CONTROL, "no-store"),
];

/// Monta o roteador com todas as rotas e as camadas de segurança.
pub fn router<P: CameraProvider + 'static>(state: AppState<P>) -> Router {
    let cors = cors_layer(&state.cors_allowed_origins);
    let mut app = routes::router::<P>()
        .with_state(state)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(axum::middleware::map_response(json_payload_too_large));
    for (name, value) in SECURITY_HEADERS {
        app = app.layer(SetResponseHeaderLayer::if_not_present(
            name,
            HeaderValue::from_static(value),
        ));
    }
    // Por fora de tudo, para que a resposta ao preflight e as de erro também
    // levem os cabeçalhos do CORS.
    match cors {
        Some(cors) => app.layer(cors),
        None => app,
    }
}

/// CORS só para as origens configuradas. Sem origens, nenhum cabeçalho de
/// CORS é enviado e o navegador barra pedidos de outros sites.
fn cors_layer(origins: &[String]) -> Option<CorsLayer> {
    let origins: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|o| {
            let value = config::is_valid_origin(o)
                .then(|| HeaderValue::from_str(o).ok())
                .flatten();
            if value.is_none() {
                tracing::warn!(origin = %o, "origem do CORS inválida ignorada");
            }
            value
        })
        .collect();
    if origins.is_empty() {
        return None;
    }
    Some(
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods([Method::GET, Method::POST])
            .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
            .expose_headers([header::RETRY_AFTER])
            // O token vai no cabeçalho, não em cookie.
            .allow_credentials(false)
            .max_age(Duration::from_secs(600)),
    )
}

/// O limite de corpo do axum responde 413 em texto; aqui vira o formato de erro da API.
async fn json_payload_too_large(response: Response) -> Response {
    let is_json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v.as_bytes().starts_with(b"application/json"));
    if response.status() == StatusCode::PAYLOAD_TOO_LARGE && !is_json {
        return ApiError::payload_too_large().into_response();
    }
    response
}

/// Sobe o servidor e roda até receber Ctrl+C.
pub async fn serve<P: CameraProvider + 'static>(
    state: AppState<P>,
    addr: SocketAddr,
) -> crate::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| crate::Error::Config(format!("não foi possível abrir {addr}: {e}")))?;
    if !addr.ip().is_loopback() {
        tracing::warn!(
            %addr,
            "o servidor fala HTTP puro: fora da rede local, deixe-o atrás de um proxy com HTTPS (docs/server.md)"
        );
    }
    tracing::info!(%addr, "servidor no ar");

    axum::serve(listener, router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("encerrando");
        })
        .await
        .map_err(|e| crate::Error::Config(format!("falha no servidor: {e}")))
}
