//! Login: troca usuário e senha da plataforma por um token de curta duração.
//!
//! É o jeito normal de o app se autenticar: o usuário entra com as mesmas
//! credenciais da plataforma do fornecedor, que não emite tokens para terceiros.
//!
//! O servidor confere as credenciais na fonte (na fase 1, a BSJ), **não guarda
//! a senha nem a chave de API do usuário** e emite um JWT com o ID do usuário
//! no `sub`, que é o que [`super::identity::TokenVerifier`] valida.
//!
//! Junto vem um token de renovação, de validade maior e fixa a partir do login.
//! Ele só serve para pedir novos tokens de acesso, e a cada renovação o
//! servidor confere na fonte se o usuário ainda existe.

use std::time::Duration;

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;

use super::access::BoxFuture;
use super::config::{AuthConfig, DEFAULT_REFRESH_TTL_SECS};
use super::identity::REFRESH_TOKEN_USE;
use super::quota::{QuotaConfig, UserQuota};
use crate::{Error, Result};

/// Fonte que confere usuário e senha.
pub trait Authenticator: Send + Sync {
    /// `Some(id)` com o ID do usuário se as credenciais estão certas, `None` se
    /// estão erradas. Falha da fonte é erro, nunca "credenciais erradas".
    fn authenticate<'a>(
        &'a self,
        user_name: &'a str,
        password: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>>>;

    /// `true` se o usuário ainda existe e pode entrar. Usado na renovação do
    /// token. Falha da fonte é erro, nunca "usuário inativo".
    fn is_active<'a>(&'a self, user_id: &'a str) -> BoxFuture<'a, Result<bool>>;
}

#[derive(Serialize)]
struct IssuedClaims<'a> {
    sub: &'a str,
    iat: i64,
    exp: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    iss: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    aud: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    token_use: Option<&'static str>,
}

/// Emite os tokens de login.
pub struct TokenIssuer {
    algorithm: Algorithm,
    key: EncodingKey,
    issuer: Option<String>,
    audience: Option<String>,
    ttl: Duration,
    refresh_ttl: Duration,
}

impl TokenIssuer {
    /// `signing_key`: chave **privada** em PEM (RS256, ES256). Em HS256 é
    /// ignorada e vale o segredo de `config.key`.
    pub fn new(config: &AuthConfig, signing_key: Option<&str>, ttl: Duration) -> Result<Self> {
        let bad_key = |e: jsonwebtoken::errors::Error| {
            Error::Config(format!("chave de assinatura inválida: {e}"))
        };
        let pem = || {
            signing_key.ok_or_else(|| {
                Error::Config(
                    "o login precisa de AUTH_JWT_SIGNING_KEY (chave privada); \
                     para só validar tokens, use AUTH_LOGIN_ENABLED=false"
                        .into(),
                )
            })
        };
        let key = match config.algorithm {
            Algorithm::HS256 => EncodingKey::from_secret(config.key.as_bytes()),
            Algorithm::RS256 => EncodingKey::from_rsa_pem(pem()?.as_bytes()),
            Algorithm::ES256 => EncodingKey::from_ec_pem(pem()?.as_bytes()),
            other => return Err(Error::Config(format!("algoritmo {other:?} não suportado"))),
        }
        .map_err(bad_key)?;
        Ok(Self {
            algorithm: config.algorithm,
            key,
            issuer: config.issuer.clone(),
            audience: config.audience.clone(),
            ttl,
            refresh_ttl: Duration::from_secs(DEFAULT_REFRESH_TTL_SECS),
        })
    }

    /// Troca a validade do token de renovação (o padrão são 7 dias).
    pub fn with_refresh_ttl(mut self, refresh_ttl: Duration) -> Self {
        self.refresh_ttl = refresh_ttl;
        self
    }

    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    pub fn refresh_ttl(&self) -> Duration {
        self.refresh_ttl
    }

    /// Token de acesso.
    pub fn issue(&self, user_id: &str) -> Result<String> {
        self.sign(user_id, self.ttl, None)
    }

    /// Token de renovação: só vale em `POST /api/v1/auth/refresh`.
    pub fn issue_refresh(&self, user_id: &str) -> Result<String> {
        self.sign(user_id, self.refresh_ttl, Some(REFRESH_TOKEN_USE))
    }

    fn sign(
        &self,
        user_id: &str,
        ttl: Duration,
        token_use: Option<&'static str>,
    ) -> Result<String> {
        let now = chrono::Utc::now().timestamp();
        let claims = IssuedClaims {
            sub: user_id,
            iat: now,
            exp: now.saturating_add(i64::try_from(ttl.as_secs()).unwrap_or(i64::MAX / 2)),
            iss: self.issuer.as_deref(),
            aud: self.audience.as_deref(),
            token_use,
        };
        encode(&Header::new(self.algorithm), &claims, &self.key)
            .map_err(|e| Error::Config(format!("não foi possível assinar o token: {e}")))
    }
}

/// Tentativas de login por usuário: o servidor repassa senhas à plataforma, e
/// isto limita quem tenta adivinhá-las. Uma tentativa certa também conta.
const LOGIN_ATTEMPTS: QuotaConfig = QuotaConfig {
    max_requests: 5,
    window: Duration::from_secs(60),
};

/// Renovações por usuário: cada uma consulta a fonte.
const REFRESH_ATTEMPTS: QuotaConfig = QuotaConfig {
    max_requests: 10,
    window: Duration::from_secs(60),
};

/// Tudo que o login precisa. Só existe se o login estiver ligado.
pub struct LoginService {
    pub authenticator: Box<dyn Authenticator>,
    pub issuer: TokenIssuer,
    pub attempts: UserQuota,
    pub refresh_attempts: UserQuota,
}

impl LoginService {
    pub fn new(authenticator: impl Authenticator + 'static, issuer: TokenIssuer) -> Self {
        Self {
            authenticator: Box::new(authenticator),
            issuer,
            attempts: UserQuota::new(LOGIN_ATTEMPTS),
            refresh_attempts: UserQuota::new(REFRESH_ATTEMPTS),
        }
    }
}
