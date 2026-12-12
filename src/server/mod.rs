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

use axum::Router;

pub use config::ServerConfig;
pub use state::AppState;

use crate::domain::CameraProvider;

/// Monta o roteador com todas as rotas.
pub fn router<P: CameraProvider + 'static>(state: AppState<P>) -> Router {
    routes::router::<P>().with_state(state)
}

/// Sobe o servidor e roda até receber Ctrl+C.
pub async fn serve<P: CameraProvider + 'static>(
    state: AppState<P>,
    addr: SocketAddr,
) -> crate::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| crate::Error::Config(format!("não foi possível abrir {addr}: {e}")))?;
    tracing::info!(%addr, "servidor no ar");

    axum::serve(listener, router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("encerrando");
        })
        .await
        .map_err(|e| crate::Error::Config(format!("falha no servidor: {e}")))
}
