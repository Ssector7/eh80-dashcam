//! Identidade do usuário: valida o token JWT emitido pela aplicação original.
//!
//! Este servidor **não emite tokens nem guarda usuários**. Ele só confere a
//! assinatura e a validade do token que a aplicação original entregou ao app,
//! e usa o campo `sub` como ID do usuário.

use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde::Deserialize;

use super::config::AuthConfig;
use super::error::ApiError;
use super::state::AppState;
use crate::domain::CameraProvider;
use crate::{Error, Result};

/// Tamanho máximo aceito para o ID do usuário (`sub`).
const MAX_USER_ID_LEN: usize = 256;

#[derive(Deserialize)]
struct Claims {
    sub: String,
}

/// Confere tokens da aplicação original.
pub struct TokenVerifier {
    key: DecodingKey,
    validation: Validation,
}

impl TokenVerifier {
    pub fn new(config: &AuthConfig) -> Result<Self> {
        let key_error =
            |e: jsonwebtoken::errors::Error| Error::Config(format!("chave do JWT inválida: {e}"));
        let key = match config.algorithm {
            Algorithm::HS256 => DecodingKey::from_secret(config.key.as_bytes()),
            Algorithm::RS256 => DecodingKey::from_rsa_pem(config.key.as_bytes()),
            Algorithm::ES256 => DecodingKey::from_ec_pem(config.key.as_bytes()),
            other => {
                return Err(Error::Config(format!("algoritmo {other:?} não suportado")));
            }
        }
        .map_err(key_error)?;

        // Só o algoritmo configurado é aceito: isso impede trocar RS256 por
        // HS256 usando a chave pública como segredo.
        let mut validation = Validation::new(config.algorithm);
        validation.leeway = 5;
        let mut required = vec!["exp", "sub"];
        if let Some(iss) = &config.issuer {
            validation.set_issuer(&[iss]);
            required.push("iss");
        }
        match &config.audience {
            Some(aud) => {
                validation.set_audience(&[aud]);
                required.push("aud");
            }
            None => validation.validate_aud = false,
        }
        validation.set_required_spec_claims(&required);

        Ok(Self { key, validation })
    }

    /// Devolve o ID do usuário se o token for válido e não tiver expirado.
    pub fn verify(&self, token: &str) -> Option<String> {
        let data = decode::<Claims>(token, &self.key, &self.validation).ok()?;
        let id = data.claims.sub;
        let valid =
            !id.is_empty() && id.len() <= MAX_USER_ID_LEN && !id.chars().any(char::is_control);
        valid.then_some(id)
    }
}

/// Usuário autenticado pelo cabeçalho `Authorization: Bearer <token>`.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: String,
}

impl<P: CameraProvider + 'static> FromRequestParts<AppState<P>> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState<P>,
    ) -> std::result::Result<Self, ApiError> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or_else(ApiError::unauthorized)?;
        let id = state
            .verifier
            .verify(token)
            .ok_or_else(ApiError::unauthorized)?;
        Ok(AuthUser { id })
    }
}
