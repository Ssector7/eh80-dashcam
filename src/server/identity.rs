//! Identidade do usuário: valida o token JWT do app.
//!
//! O token vem do login deste servidor ou, opcionalmente, de outro emissor que
//! assine com a chave configurada. Aqui só se confere a assinatura, a validade
//! e o corte global, e o campo `sub` vira o ID do usuário.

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

/// Valor do claim [`TOKEN_USE_CLAIM`] nos tokens de renovação.
pub const REFRESH_TOKEN_USE: &str = "refresh";
/// Claim que separa o token de renovação do token de acesso.
pub const TOKEN_USE_CLAIM: &str = "token_use";

#[derive(Deserialize)]
struct Claims {
    sub: String,
    iat: Option<i64>,
    token_use: Option<String>,
}

/// Que tipo de token a rota espera.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    /// Token de acesso: sem `token_use` (emissor externo) ou `access`.
    Access,
    /// Token de renovação, emitido só pelo login deste servidor.
    Refresh,
}

/// Confere os tokens.
pub struct TokenVerifier {
    /// Chave atual e, durante uma rotação, a anterior.
    keys: Vec<DecodingKey>,
    validation: Validation,
    not_before: Option<i64>,
}

fn decoding_key(algorithm: Algorithm, key: &str) -> Result<DecodingKey> {
    match algorithm {
        Algorithm::HS256 => DecodingKey::from_secret(key.as_bytes()),
        Algorithm::RS256 => DecodingKey::from_rsa_pem(key.as_bytes()),
        Algorithm::ES256 => DecodingKey::from_ec_pem(key.as_bytes()),
        other => return Err(Error::Config(format!("algoritmo {other:?} não suportado"))),
    }
    .map_err(|e| Error::Config(format!("chave do JWT inválida: {e}")))
}

impl TokenVerifier {
    pub fn new(config: &AuthConfig) -> Result<Self> {
        let mut keys = vec![decoding_key(config.algorithm, &config.key)?];
        if let Some(previous) = &config.previous_key {
            keys.push(decoding_key(config.algorithm, previous)?);
        }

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

        Ok(Self {
            keys,
            validation,
            not_before: config.not_before,
        })
    }

    /// Devolve o ID do usuário se o token de acesso for válido e não tiver expirado.
    pub fn verify(&self, token: &str) -> Option<String> {
        self.check(token, TokenKind::Access)
    }

    /// Como [`Self::verify`], mas para o token de renovação. Um não vale pelo outro.
    pub fn verify_refresh(&self, token: &str) -> Option<String> {
        self.check(token, TokenKind::Refresh)
    }

    fn check(&self, token: &str, kind: TokenKind) -> Option<String> {
        let claims = self
            .keys
            .iter()
            .find_map(|key| decode::<Claims>(token, key, &self.validation).ok())?
            .claims;

        let token_kind = match claims.token_use.as_deref() {
            None | Some("access") => TokenKind::Access,
            Some(REFRESH_TOKEN_USE) => TokenKind::Refresh,
            Some(_) => return None,
        };
        if token_kind != kind {
            return None;
        }
        if let Some(cutoff) = self.not_before {
            // Com o corte, token sem `iat` é recusado: não dá para saber quando foi emitido.
            if claims.iat? < cutoff {
                return None;
            }
        }

        let id = claims.sub;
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
