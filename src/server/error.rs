//! Erros da API HTTP e a conversão a partir de [`crate::Error`].
//!
//! Detalhes internos (códigos da plataforma, mensagens do banco) vão para o
//! log e nunca para o cliente.

use axum::Json;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::Error;

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
    retry_after_secs: Option<u64>,
}

impl ApiError {
    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            retry_after_secs: None,
        }
    }

    pub fn unauthorized() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "credenciais inválidas ou ausentes",
        )
    }

    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "recurso não encontrado")
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "bad_request", message)
    }

    /// Cota do usuário esgotada: 429 com `Retry-After`.
    pub fn quota_exceeded(retry_after: std::time::Duration) -> Self {
        let mut e = Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "quota_exceeded",
            "limite de pedidos atingido, tente de novo em instantes",
        );
        e.retry_after_secs = Some(retry_after.as_secs().saturating_add(1));
        e
    }

    /// Corpo da requisição acima do limite.
    pub fn payload_too_large() -> Self {
        Self::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "payload_too_large",
            "corpo da requisição grande demais",
        )
    }

    /// Usuário ou senha errados. A mesma resposta para usuário inexistente.
    pub fn invalid_credentials() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
            "usuário ou senha incorretos",
        )
    }

    pub fn status(&self) -> StatusCode {
        self.status
    }
}

impl From<Error> for ApiError {
    fn from(err: Error) -> Self {
        // O detalhe fica no log; o cliente recebe uma mensagem genérica.
        tracing::error!(error = %err, "erro ao atender a requisição");
        match err {
            Error::RateLimited(_) => Self {
                status: StatusCode::SERVICE_UNAVAILABLE,
                code: "rate_limited",
                message: "a plataforma está limitando as requisições, tente de novo em instantes"
                    .into(),
                retry_after_secs: Some(5),
            },
            Error::Throttled { retry_after } => Self {
                status: StatusCode::SERVICE_UNAVAILABLE,
                code: "rate_limited",
                message: "limite de consultas atingido, tente de novo em instantes".into(),
                // arredonda para cima e nunca devolve 0
                retry_after_secs: Some(retry_after.as_secs().saturating_add(1)),
            },
            Error::PlatformTimeout(_) => Self::new(
                StatusCode::GATEWAY_TIMEOUT,
                "platform_timeout",
                "a plataforma demorou demais para responder",
            ),
            Error::CommandRejected { .. } => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "command_rejected",
                "a plataforma recusou o comando para esta câmera",
            ),
            Error::Http(_)
            | Error::Platform { .. }
            | Error::EmptyData
            | Error::BadRequest(_)
            | Error::Unauthorized(_)
            | Error::InvalidKey(_) => Self::new(
                StatusCode::BAD_GATEWAY,
                "platform_error",
                "falha ao falar com a plataforma da câmera",
            ),
            Error::Access(_) => Self::new(
                StatusCode::BAD_GATEWAY,
                "access_error",
                "falha ao consultar as permissões do usuário",
            ),
            Error::Config(_) | Error::MissingEnv(_) => Self::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "erro interno do servidor",
            ),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = Json(json!({ "error": { "code": self.code, "message": self.message } }));
        let mut response = (self.status, body).into_response();
        if let Some(secs) = self.retry_after_secs {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, secs.into());
        }
        response
    }
}
