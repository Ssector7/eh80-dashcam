//! Configuração do servidor, lida de variáveis de ambiente.

use std::net::SocketAddr;
use std::time::Duration;

use jsonwebtoken::Algorithm;

use super::quota::QuotaConfig;
use crate::{Error, Result};

pub const ENV_BIND_ADDR: &str = "BIND_ADDR";
pub const ENV_AUTH_JWT_ALG: &str = "AUTH_JWT_ALG";
pub const ENV_AUTH_JWT_KEY: &str = "AUTH_JWT_KEY";
pub const ENV_AUTH_JWT_KEY_FILE: &str = "AUTH_JWT_KEY_FILE";
pub const ENV_AUTH_JWT_ISSUER: &str = "AUTH_JWT_ISSUER";
pub const ENV_AUTH_JWT_AUDIENCE: &str = "AUTH_JWT_AUDIENCE";
pub const ENV_ACCESS_CACHE_TTL_SECS: &str = "ACCESS_CACHE_TTL_SECS";
pub const ENV_ALARM_USER_LIMIT_PER_MIN: &str = "ALARM_USER_LIMIT_PER_MIN";

/// Tamanho mínimo do segredo HS256, em bytes.
pub const MIN_HS256_SECRET_LEN: usize = 32;

/// Como validar os tokens de login.
#[derive(Clone)]
pub struct AuthConfig {
    pub algorithm: Algorithm,
    /// Segredo (HS256) ou chave pública em PEM (RS256 e ES256).
    pub key: String,
    pub issuer: Option<String>,
    pub audience: Option<String>,
}

#[derive(Clone)]
pub struct ServerConfig {
    pub bind_addr: SocketAddr,
    pub auth: AuthConfig,
    /// Quanto tempo a lista de câmeras de um usuário fica em cache.
    pub access_cache_ttl: Duration,
    /// Pedidos de alertas por minuto, por usuário. `0` desliga a cota.
    pub alarm_user_limit_per_min: u32,
}

impl std::fmt::Debug for ServerConfig {
    // Não mostra chaves nem segredos.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerConfig")
            .field("bind_addr", &self.bind_addr)
            .field("algorithm", &self.auth.algorithm)
            .field("access_cache_ttl", &self.access_cache_ttl)
            .finish_non_exhaustive()
    }
}

fn optional(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

impl AuthConfig {
    pub fn from_env() -> Result<Self> {
        let algorithm = match optional(ENV_AUTH_JWT_ALG).as_deref().unwrap_or("RS256") {
            "HS256" => Algorithm::HS256,
            "RS256" => Algorithm::RS256,
            "ES256" => Algorithm::ES256,
            other => {
                return Err(Error::Config(format!(
                    "{ENV_AUTH_JWT_ALG} deve ser HS256, RS256 ou ES256 (recebido {other:?})"
                )));
            }
        };

        let key = match (optional(ENV_AUTH_JWT_KEY), optional(ENV_AUTH_JWT_KEY_FILE)) {
            (Some(key), None) => key,
            (None, Some(path)) => std::fs::read_to_string(&path).map_err(|e| {
                Error::Config(format!("não foi possível ler {ENV_AUTH_JWT_KEY_FILE}: {e}"))
            })?,
            (Some(_), Some(_)) => {
                return Err(Error::Config(format!(
                    "use só um entre {ENV_AUTH_JWT_KEY} e {ENV_AUTH_JWT_KEY_FILE}"
                )));
            }
            (None, None) => return Err(Error::MissingEnv(ENV_AUTH_JWT_KEY)),
        };
        if algorithm == Algorithm::HS256 && key.len() < MIN_HS256_SECRET_LEN {
            return Err(Error::Config(format!(
                "o segredo HS256 precisa ter pelo menos {MIN_HS256_SECRET_LEN} caracteres"
            )));
        }

        Ok(Self {
            algorithm,
            key,
            issuer: optional(ENV_AUTH_JWT_ISSUER),
            audience: optional(ENV_AUTH_JWT_AUDIENCE),
        })
    }
}

impl ServerConfig {
    /// Veja `docs/server.md` para a lista de variáveis.
    pub fn from_env() -> Result<Self> {
        let bind_addr = std::env::var(ENV_BIND_ADDR)
            .unwrap_or_else(|_| "127.0.0.1:3000".into())
            .parse()
            .map_err(|e| Error::Config(format!("{ENV_BIND_ADDR} inválido: {e}")))?;

        let ttl_secs: u64 = match optional(ENV_ACCESS_CACHE_TTL_SECS) {
            Some(v) => v
                .parse()
                .map_err(|e| Error::Config(format!("{ENV_ACCESS_CACHE_TTL_SECS} inválido: {e}")))?,
            None => 60,
        };

        let alarm_user_limit_per_min: u32 = match optional(ENV_ALARM_USER_LIMIT_PER_MIN) {
            Some(v) => v.parse().map_err(|e| {
                Error::Config(format!("{ENV_ALARM_USER_LIMIT_PER_MIN} inválido: {e}"))
            })?,
            None => QuotaConfig::default().max_requests,
        };

        Ok(Self {
            bind_addr,
            auth: AuthConfig::from_env()?,
            access_cache_ttl: Duration::from_secs(ttl_secs),
            alarm_user_limit_per_min,
        })
    }
}
