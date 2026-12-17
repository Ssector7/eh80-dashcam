//! Configuração do servidor, lida de variáveis de ambiente.

use std::net::SocketAddr;
use std::ops::RangeInclusive;
use std::time::Duration;

use jsonwebtoken::Algorithm;

use super::quota::QuotaConfig;
use crate::{Error, Result};

pub const ENV_BIND_ADDR: &str = "BIND_ADDR";
pub const ENV_AUTH_JWT_ALG: &str = "AUTH_JWT_ALG";
pub const ENV_AUTH_JWT_KEY: &str = "AUTH_JWT_KEY";
pub const ENV_AUTH_JWT_KEY_FILE: &str = "AUTH_JWT_KEY_FILE";
pub const ENV_AUTH_JWT_PREVIOUS_KEY: &str = "AUTH_JWT_PREVIOUS_KEY";
pub const ENV_AUTH_JWT_PREVIOUS_KEY_FILE: &str = "AUTH_JWT_PREVIOUS_KEY_FILE";
pub const ENV_AUTH_JWT_ISSUER: &str = "AUTH_JWT_ISSUER";
pub const ENV_AUTH_JWT_AUDIENCE: &str = "AUTH_JWT_AUDIENCE";
pub const ENV_AUTH_TOKENS_NOT_BEFORE: &str = "AUTH_TOKENS_NOT_BEFORE";
pub const ENV_ACCESS_CACHE_TTL_SECS: &str = "ACCESS_CACHE_TTL_SECS";
pub const ENV_ALARM_USER_LIMIT_PER_MIN: &str = "ALARM_USER_LIMIT_PER_MIN";
pub const ENV_AUTH_LOGIN_ENABLED: &str = "AUTH_LOGIN_ENABLED";
pub const ENV_AUTH_JWT_SIGNING_KEY: &str = "AUTH_JWT_SIGNING_KEY";
pub const ENV_AUTH_JWT_SIGNING_KEY_FILE: &str = "AUTH_JWT_SIGNING_KEY_FILE";
pub const ENV_AUTH_TOKEN_TTL_SECS: &str = "AUTH_TOKEN_TTL_SECS";
pub const ENV_AUTH_REFRESH_TTL_SECS: &str = "AUTH_REFRESH_TTL_SECS";
pub const ENV_CORS_ALLOWED_ORIGINS: &str = "CORS_ALLOWED_ORIGINS";
pub const ENV_VIDEO_SESSIONS_PER_DAY: &str = "VIDEO_SESSIONS_PER_DAY";
pub const ENV_VIDEO_MAX_SESSION_SECS: &str = "VIDEO_MAX_SESSION_SECS";

/// Tamanho mínimo do segredo HS256, em bytes.
pub const MIN_HS256_SECRET_LEN: usize = 32;

/// Validade padrão e limites do token emitido, em segundos.
const DEFAULT_TOKEN_TTL_SECS: u64 = 3600;
const TOKEN_TTL_RANGE: RangeInclusive<u64> = 60..=86_400;
/// Validade padrão e limites do token de renovação: 7 dias, de 5 minutos a 30 dias.
pub const DEFAULT_REFRESH_TTL_SECS: u64 = 7 * 86_400;
const REFRESH_TTL_RANGE: RangeInclusive<u64> = 300..=30 * 86_400;
/// Sessões de vídeo por usuário a cada 24 h, e duração máxima de cada uma (#22).
pub const DEFAULT_VIDEO_SESSIONS_PER_DAY: u32 = 10;
pub const DEFAULT_VIDEO_MAX_SESSION_SECS: u64 = 300;
const VIDEO_MAX_SESSION_RANGE: RangeInclusive<u64> = 30..=3600;

/// Como validar os tokens de login.
#[derive(Clone)]
pub struct AuthConfig {
    pub algorithm: Algorithm,
    /// Segredo (HS256) ou chave pública em PEM (RS256 e ES256).
    pub key: String,
    pub issuer: Option<String>,
    pub audience: Option<String>,
    /// Chave anterior, aceita só na validação, durante a rotação de chave.
    pub previous_key: Option<String>,
    /// Corte global, em segundos Unix: tokens emitidos antes (`iat`) são recusados.
    pub not_before: Option<i64>,
}

/// Configuração do login (`POST /api/v1/auth/login`). Existe a menos que
/// `AUTH_LOGIN_ENABLED=false`.
#[derive(Clone)]
pub struct LoginConfig {
    /// Chave **privada** em PEM (RS256, ES256). Em HS256 vale o segredo de `AUTH_JWT_KEY`.
    pub signing_key: Option<String>,
    /// Validade do token emitido.
    pub token_ttl: Duration,
    /// Validade do token de renovação, contada a partir do login.
    pub refresh_ttl: Duration,
}

#[derive(Clone)]
pub struct ServerConfig {
    pub bind_addr: SocketAddr,
    pub auth: AuthConfig,
    /// Quanto tempo a lista de câmeras de um usuário fica em cache.
    pub access_cache_ttl: Duration,
    /// Pedidos de alertas por minuto, por usuário. `0` desliga a cota.
    pub alarm_user_limit_per_min: u32,
    pub login: Option<LoginConfig>,
    /// Origens aceitas pelo CORS (versão web). Vazio desliga o CORS.
    pub cors_allowed_origins: Vec<String>,
    /// Sessões de vídeo por usuário a cada 24 h. `0` desliga a cota.
    pub video_sessions_per_day: u32,
    /// Duração máxima de uma sessão de vídeo, informada ao app.
    pub video_max_session_secs: u64,
}

impl std::fmt::Debug for ServerConfig {
    // Não mostra chaves nem segredos.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerConfig")
            .field("bind_addr", &self.bind_addr)
            .field("algorithm", &self.auth.algorithm)
            .field("access_cache_ttl", &self.access_cache_ttl)
            .field("cors_allowed_origins", &self.cors_allowed_origins)
            .field("video_sessions_per_day", &self.video_sessions_per_day)
            .field("video_max_session_secs", &self.video_max_session_secs)
            .finish_non_exhaustive()
    }
}

fn optional(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Lê uma chave da variável `name` ou do arquivo indicado em `file_name`.
fn key_from_env(name: &str, file_name: &str) -> Result<Option<String>> {
    match (optional(name), optional(file_name)) {
        (Some(key), None) => Ok(Some(key)),
        (None, Some(path)) => std::fs::read_to_string(&path)
            .map(Some)
            .map_err(|e| Error::Config(format!("não foi possível ler {file_name}: {e}"))),
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Err(Error::Config(format!(
            "use só um entre {name} e {file_name}"
        ))),
    }
}

/// Duração em segundos, com padrão e limites.
fn secs_from_env(name: &str, default: u64, range: RangeInclusive<u64>) -> Result<u64> {
    let secs = match optional(name) {
        Some(v) => v
            .trim()
            .parse()
            .map_err(|e| Error::Config(format!("{name} inválido: {e}")))?,
        None => default,
    };
    if !range.contains(&secs) {
        return Err(Error::Config(format!(
            "{name} deve ficar entre {} e {} segundos",
            range.start(),
            range.end()
        )));
    }
    Ok(secs)
}

/// Confere uma origem do CORS: `http(s)://host[:porta]`, sem caminho nem barra final.
pub fn is_valid_origin(origin: &str) -> bool {
    let Some(rest) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return false;
    };
    !rest.is_empty()
        && rest.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'.' | b'-' | b':' | b'[' | b']')
        })
}

/// Lê `CORS_ALLOWED_ORIGINS`: origens separadas por vírgula. `*` não é aceito.
pub fn parse_cors_origins(raw: &str) -> Result<Vec<String>> {
    let mut origins = Vec::new();
    for origin in raw.split(',').map(str::trim).filter(|o| !o.is_empty()) {
        if !is_valid_origin(origin) {
            return Err(Error::Config(format!(
                "{ENV_CORS_ALLOWED_ORIGINS}: origem inválida {origin:?} \
                 (use https://host[:porta] em minúsculas, sem caminho; * não é aceito)"
            )));
        }
        origins.push(origin.to_owned());
    }
    Ok(origins)
}

/// Lê o valor de `AUTH_LOGIN_ENABLED`. Sem a variável o login fica **ligado**:
/// é o jeito normal de o app obter um token, com as credenciais da plataforma.
pub fn parse_login_enabled(raw: Option<&str>) -> Result<bool> {
    match raw.map(str::trim) {
        None | Some("true") | Some("1") => Ok(true),
        Some("false") | Some("0") => Ok(false),
        Some(other) => Err(Error::Config(format!(
            "{ENV_AUTH_LOGIN_ENABLED} deve ser true ou false (recebido {other:?})"
        ))),
    }
}

impl LoginConfig {
    /// `None` se o login foi desligado com `AUTH_LOGIN_ENABLED=false`.
    pub fn from_env() -> Result<Option<Self>> {
        if !parse_login_enabled(optional(ENV_AUTH_LOGIN_ENABLED).as_deref())? {
            return Ok(None);
        }
        let signing_key = key_from_env(ENV_AUTH_JWT_SIGNING_KEY, ENV_AUTH_JWT_SIGNING_KEY_FILE)?;
        let ttl_secs = secs_from_env(
            ENV_AUTH_TOKEN_TTL_SECS,
            DEFAULT_TOKEN_TTL_SECS,
            TOKEN_TTL_RANGE,
        )?;
        let refresh_secs = secs_from_env(
            ENV_AUTH_REFRESH_TTL_SECS,
            DEFAULT_REFRESH_TTL_SECS,
            REFRESH_TTL_RANGE,
        )?;
        if refresh_secs < ttl_secs {
            return Err(Error::Config(format!(
                "{ENV_AUTH_REFRESH_TTL_SECS} não pode ser menor que {ENV_AUTH_TOKEN_TTL_SECS}"
            )));
        }
        Ok(Some(Self {
            signing_key,
            token_ttl: Duration::from_secs(ttl_secs),
            refresh_ttl: Duration::from_secs(refresh_secs),
        }))
    }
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

        let key = key_from_env(ENV_AUTH_JWT_KEY, ENV_AUTH_JWT_KEY_FILE)?
            .ok_or(Error::MissingEnv(ENV_AUTH_JWT_KEY))?;
        let previous_key = key_from_env(ENV_AUTH_JWT_PREVIOUS_KEY, ENV_AUTH_JWT_PREVIOUS_KEY_FILE)?;
        if algorithm == Algorithm::HS256
            && std::iter::once(&key)
                .chain(&previous_key)
                .any(|k| k.len() < MIN_HS256_SECRET_LEN)
        {
            return Err(Error::Config(format!(
                "o segredo HS256 precisa ter pelo menos {MIN_HS256_SECRET_LEN} caracteres"
            )));
        }

        let not_before = match optional(ENV_AUTH_TOKENS_NOT_BEFORE) {
            Some(v) => Some(
                chrono::DateTime::parse_from_rfc3339(v.trim())
                    .map_err(|e| {
                        Error::Config(format!(
                            "{ENV_AUTH_TOKENS_NOT_BEFORE} deve estar em RFC 3339: {e}"
                        ))
                    })?
                    .timestamp(),
            ),
            None => None,
        };
        // Um corte no futuro recusaria até os tokens emitidos agora.
        if not_before.is_some_and(|t| t > chrono::Utc::now().timestamp()) {
            return Err(Error::Config(format!(
                "{ENV_AUTH_TOKENS_NOT_BEFORE} não pode estar no futuro"
            )));
        }

        Ok(Self {
            algorithm,
            key,
            issuer: optional(ENV_AUTH_JWT_ISSUER),
            audience: optional(ENV_AUTH_JWT_AUDIENCE),
            previous_key,
            not_before,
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

        let video_sessions_per_day: u32 = match optional(ENV_VIDEO_SESSIONS_PER_DAY) {
            Some(v) => v.trim().parse().map_err(|e| {
                Error::Config(format!("{ENV_VIDEO_SESSIONS_PER_DAY} inválido: {e}"))
            })?,
            None => DEFAULT_VIDEO_SESSIONS_PER_DAY,
        };
        let video_max_session_secs = secs_from_env(
            ENV_VIDEO_MAX_SESSION_SECS,
            DEFAULT_VIDEO_MAX_SESSION_SECS,
            VIDEO_MAX_SESSION_RANGE,
        )?;

        let cors_allowed_origins = match optional(ENV_CORS_ALLOWED_ORIGINS) {
            Some(raw) => parse_cors_origins(&raw)?,
            None => Vec::new(),
        };

        Ok(Self {
            bind_addr,
            auth: AuthConfig::from_env()?,
            access_cache_ttl: Duration::from_secs(ttl_secs),
            alarm_user_limit_per_min,
            login: LoginConfig::from_env()?,
            cors_allowed_origins,
            video_sessions_per_day,
            video_max_session_secs,
        })
    }
}
