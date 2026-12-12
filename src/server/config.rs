//! Configuração do servidor, lida de variáveis de ambiente.

use std::net::SocketAddr;
use std::time::Duration;

use crate::{Error, Result};

pub const ENV_BIND_ADDR: &str = "BIND_ADDR";
pub const ENV_DATABASE_URL: &str = "DATABASE_URL";
pub const ENV_JWT_SECRET: &str = "JWT_SECRET";
pub const ENV_TOKEN_TTL_SECS: &str = "JWT_TTL_SECS";

/// Tamanho mínimo do segredo do JWT, em bytes.
pub const MIN_JWT_SECRET_LEN: usize = 32;

#[derive(Clone)]
pub struct ServerConfig {
    pub bind_addr: SocketAddr,
    pub database_url: String,
    pub jwt_secret: String,
    pub token_ttl: Duration,
}

impl std::fmt::Debug for ServerConfig {
    // Não mostra o segredo.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerConfig")
            .field("bind_addr", &self.bind_addr)
            .field("database_url", &self.database_url)
            .field("token_ttl", &self.token_ttl)
            .finish_non_exhaustive()
    }
}

/// Endereço do banco. Por padrão, um arquivo SQLite local.
pub fn database_url_from_env() -> String {
    std::env::var(ENV_DATABASE_URL).unwrap_or_else(|_| "sqlite://eh80.db".into())
}

impl ServerConfig {
    /// `JWT_SECRET` é obrigatório. `BIND_ADDR` (padrão `127.0.0.1:3000`),
    /// `DATABASE_URL` e `JWT_TTL_SECS` (padrão 3600) são opcionais.
    pub fn from_env() -> Result<Self> {
        let jwt_secret =
            std::env::var(ENV_JWT_SECRET).map_err(|_| Error::MissingEnv(ENV_JWT_SECRET))?;
        if jwt_secret.len() < MIN_JWT_SECRET_LEN {
            return Err(Error::Config(format!(
                "{ENV_JWT_SECRET} precisa ter pelo menos {MIN_JWT_SECRET_LEN} caracteres"
            )));
        }

        let bind_addr = std::env::var(ENV_BIND_ADDR)
            .unwrap_or_else(|_| "127.0.0.1:3000".into())
            .parse()
            .map_err(|e| Error::Config(format!("{ENV_BIND_ADDR} inválido: {e}")))?;

        let ttl_secs: u64 = match std::env::var(ENV_TOKEN_TTL_SECS) {
            Ok(v) => v
                .parse()
                .map_err(|e| Error::Config(format!("{ENV_TOKEN_TTL_SECS} inválido: {e}")))?,
            Err(_) => 3600,
        };

        Ok(Self {
            bind_addr,
            database_url: database_url_from_env(),
            jwt_secret,
            token_ttl: Duration::from_secs(ttl_secs),
        })
    }
}
