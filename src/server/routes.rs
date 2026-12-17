//! Rotas HTTP de leitura e acesso às câmeras. Tudo em `/api/v1` exige
//! `Authorization: Bearer <token>`, obtido em `POST /api/v1/auth/login`.

use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Duration, Timelike, Utc};
use serde::{Deserialize, Serialize};

use super::access::is_valid_device_id;
use super::dto::{AlarmDto, AlarmPageDto, CommandStatusDto, DeviceDto};
use super::error::ApiError;
use super::identity::AuthUser;
use super::state::AppState;
use crate::domain::{AlarmQuery, AlarmSource, CameraProvider, Command, CommandId, DeviceId};

pub fn router<P: CameraProvider + 'static>() -> Router<AppState<P>> {
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/devices", get(list_devices::<P>))
        .route("/api/v1/devices/{id}", get(get_device::<P>))
        .route("/api/v1/devices/{id}/commands", post(send_command::<P>))
        .route("/api/v1/devices/{id}/video", get(video_access::<P>))
        .route("/api/v1/devices/{id}/alarms", get(device_alarms::<P>))
        .route("/api/v1/alarms", get(all_alarms::<P>))
        .route("/api/v1/auth/login", post(login::<P>))
        .route("/api/v1/auth/refresh", post(refresh::<P>))
        .route(
            "/api/v1/devices/{id}/commands/{command_id}",
            get(command_status::<P>),
        )
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

// ---- Câmeras ----

/// Confere que o usuário tem acesso à câmera. Sem acesso, responde 404 como
/// se ela não existisse, para não revelar quais IDs existem.
async fn require_device<P: CameraProvider + 'static>(
    state: &AppState<P>,
    user: &AuthUser,
    device_id: &str,
) -> Result<DeviceId, ApiError> {
    if !is_valid_device_id(device_id) {
        return Err(ApiError::not_found());
    }
    let allowed = state.access.devices_for(&user.id).await?;
    if !allowed.iter().any(|d| d == device_id) {
        return Err(ApiError::not_found());
    }
    Ok(DeviceId::new(device_id))
}

async fn list_devices<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
) -> Result<Json<Vec<DeviceDto>>, ApiError> {
    let ids: Vec<DeviceId> = state
        .access
        .devices_for(&user.id)
        .await?
        .iter()
        .cloned()
        .map(DeviceId)
        .collect();
    if ids.is_empty() {
        return Ok(Json(Vec::new()));
    }
    let snapshots = state.provider.snapshots(&ids).await?;
    Ok(Json(snapshots.into_iter().map(DeviceDto::from).collect()))
}

async fn get_device<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
    Path(id): Path<String>,
) -> Result<Json<DeviceDto>, ApiError> {
    let device = require_device(&state, &user, &id).await?;
    let snapshots = state
        .provider
        .snapshots(std::slice::from_ref(&device))
        .await?;
    snapshots
        .into_iter()
        .next()
        .map(|s| Json(DeviceDto::from(s)))
        .ok_or_else(ApiError::not_found)
}

// ---- Comandos ----

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
enum CommandRequest {
    Wake,
    Snapshot {
        channel: Option<u8>,
        resolution: Option<u8>,
    },
    ReportInterval {
        acc_on_secs: u32,
        acc_off_secs: u32,
    },
}

/// Intervalo aceito pela câmera: `0` desliga, senão de 3 a 10.800 s.
fn valid_interval(secs: u32) -> bool {
    secs == 0 || (3..=10_800).contains(&secs)
}

impl CommandRequest {
    fn into_command(self) -> Result<Command, ApiError> {
        match self {
            CommandRequest::Wake => Ok(Command::Wake),
            CommandRequest::Snapshot {
                channel,
                resolution,
            } => {
                let channel = channel.unwrap_or(1);
                let resolution = resolution.unwrap_or(1);
                if channel > 16 {
                    return Err(ApiError::bad_request("channel deve ser de 0 a 16"));
                }
                if !(1..=8).contains(&resolution) {
                    return Err(ApiError::bad_request("resolution deve ser de 1 a 8"));
                }
                Ok(Command::Snapshot {
                    channel,
                    resolution,
                })
            }
            CommandRequest::ReportInterval {
                acc_on_secs,
                acc_off_secs,
            } => {
                if !valid_interval(acc_on_secs) || !valid_interval(acc_off_secs) {
                    return Err(ApiError::bad_request(
                        "acc_on_secs e acc_off_secs devem ser 0 ou de 3 a 10800",
                    ));
                }
                Ok(Command::ReportInterval {
                    acc_on_secs,
                    acc_off_secs,
                })
            }
        }
    }
}

#[derive(Serialize)]
struct CommandAccepted {
    command_id: String,
}

async fn send_command<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<CommandRequest>,
) -> Result<(StatusCode, Json<CommandAccepted>), ApiError> {
    let device = require_device(&state, &user, &id).await?;
    let command = req.into_command()?;

    let command_id = state.provider.send_command(&device, command).await?;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandAccepted {
            command_id: command_id.0,
        }),
    ))
}

/// Resultado de um comando. Exige acesso à câmera da rota, mas a plataforma
/// identifica o comando só pelo UUID, então não há como conferir que ele é
/// mesmo dessa câmera (veja `docs/server.md`).
async fn command_status<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
    Path((id, command_id)): Path<(String, String)>,
) -> Result<Json<CommandStatusDto>, ApiError> {
    require_device(&state, &user, &id).await?;
    if !is_valid_command_id(&command_id) {
        return Err(ApiError::not_found());
    }
    let status = state
        .provider
        .command_status(&CommandId(command_id))
        .await?;
    Ok(Json(status.into()))
}

/// UUID da plataforma: letras, números e hífens, até 64 caracteres.
fn is_valid_command_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

// ---- Vídeo ----

#[derive(Serialize)]
struct VideoAccessResponse {
    device_id: String,
    token: String,
    expires_in_secs: u64,
    /// O app deve fechar o player depois deste tempo: o token só vale para
    /// abrir a conexão, e um stream aberto continua até alguém fechar.
    max_session_secs: u64,
    /// `codetype` do player: 1 é o stream secundário, que gasta menos dados.
    codetype: u8,
}

async fn video_access<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
    Path(id): Path<String>,
) -> Result<Json<VideoAccessResponse>, ApiError> {
    let device = require_device(&state, &user, &id).await?;
    // Conta só pedidos de câmeras às quais o usuário tem acesso.
    state
        .video_quota
        .check(&user.id)
        .map_err(ApiError::quota_exceeded)?;
    let access = state.provider.video_access().await?;
    Ok(Json(VideoAccessResponse {
        device_id: device.0,
        token: access.token,
        expires_in_secs: access.valid_for.as_secs(),
        max_session_secs: state.video_max_session.as_secs(),
        codetype: 1,
    }))
}

// ---- Alertas ----

/// Janela padrão quando o app não manda `from`.
const DEFAULT_ALARM_WINDOW: Duration = Duration::hours(24);
/// Maior intervalo aceito numa consulta de alertas.
const MAX_ALARM_RANGE: Duration = Duration::days(31);
const DEFAULT_PAGE_SIZE: u32 = 50;
const MAX_PAGE_SIZE: u32 = 100;
/// Teto da página, para não repassar `pageNumber` absurdo à plataforma.
const MAX_PAGE: u32 = 10_000;

/// Parâmetros como texto: um valor inválido vira 400 no formato da API, em vez
/// da rejeição padrão do axum.
#[derive(Deserialize)]
struct AlarmParams {
    from: Option<String>,
    to: Option<String>,
    source: Option<String>,
    active: Option<String>,
    page: Option<String>,
    page_size: Option<String>,
}

impl AlarmParams {
    fn into_query(self) -> Result<AlarmQuery, ApiError> {
        let active = match self.active.as_deref() {
            None | Some("false") => false,
            Some("true") => true,
            Some(_) => return Err(ApiError::bad_request("active deve ser true ou false")),
        };
        if active && (self.from.is_some() || self.to.is_some()) {
            return Err(ApiError::bad_request(
                "com active a janela é fixa (24 h): não use from nem to",
            ));
        }
        if active && self.source.as_deref() == Some("ai") {
            return Err(ApiError::bad_request(
                "com active só há alarmes comuns: use source=general ou all",
            ));
        }
        let to = match self.to {
            Some(s) => parse_time("to", &s)?,
            // Sem segundos: pedidos repetidos no mesmo minuto repetem a consulta
            // e caem no cache, que protege o limite da plataforma.
            None => Utc::now()
                .with_second(0)
                .and_then(|t| t.with_nanosecond(0))
                .unwrap_or_else(Utc::now),
        };
        let from = match self.from {
            Some(s) => parse_time("from", &s)?,
            None => to - DEFAULT_ALARM_WINDOW,
        };
        if from >= to {
            return Err(ApiError::bad_request("from deve ser anterior a to"));
        }
        if to - from > MAX_ALARM_RANGE {
            return Err(ApiError::bad_request(
                "o intervalo pode ter no máximo 31 dias",
            ));
        }
        let source = match self.source.as_deref() {
            None | Some("all") => None,
            Some("general") => Some(AlarmSource::General),
            Some("ai") => Some(AlarmSource::Ai),
            Some(_) => {
                return Err(ApiError::bad_request("source deve ser all, general ou ai"));
            }
        };
        let page = parse_number("page", self.page, 1, 1..=MAX_PAGE)?;
        let page_size = parse_number(
            "page_size",
            self.page_size,
            DEFAULT_PAGE_SIZE,
            1..=MAX_PAGE_SIZE,
        )?;
        Ok(AlarmQuery {
            from,
            to,
            source,
            active,
            page,
            page_size,
        })
    }
}

fn parse_time(name: &str, value: &str) -> Result<DateTime<Utc>, ApiError> {
    DateTime::parse_from_rfc3339(value)
        .map(|t| t.with_timezone(&Utc))
        .map_err(|_| ApiError::bad_request(format!("{name} deve estar em RFC 3339")))
}

fn parse_number(
    name: &str,
    value: Option<String>,
    default: u32,
    range: std::ops::RangeInclusive<u32>,
) -> Result<u32, ApiError> {
    let Some(value) = value else {
        return Ok(default);
    };
    value
        .parse::<u32>()
        .ok()
        .filter(|n| range.contains(n))
        .ok_or_else(|| {
            ApiError::bad_request(format!(
                "{name} deve ser de {} a {}",
                range.start(),
                range.end()
            ))
        })
}

async fn alarm_page<P: CameraProvider + 'static>(
    state: &AppState<P>,
    user: &AuthUser,
    devices: &[DeviceId],
    query: AlarmQuery,
) -> Result<Json<AlarmPageDto>, ApiError> {
    let (page, page_size) = (query.page, query.page_size);
    // Sem câmeras não há o que perguntar à plataforma.
    let result = if devices.is_empty() {
        crate::domain::AlarmPage {
            items: Vec::new(),
            total: Some(0),
        }
    } else {
        // Só pedidos que chegam à plataforma gastam a cota.
        state
            .alarm_quota
            .check(&user.id)
            .map_err(ApiError::quota_exceeded)?;
        state.provider.alarms(devices, &query).await?
    };
    Ok(Json(AlarmPageDto {
        items: result.items.into_iter().map(AlarmDto::from).collect(),
        page,
        page_size,
        total: result.total,
    }))
}

async fn device_alarms<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
    Path(id): Path<String>,
    Query(params): Query<AlarmParams>,
) -> Result<Json<AlarmPageDto>, ApiError> {
    let device = require_device(&state, &user, &id).await?;
    let query = params.into_query()?;
    alarm_page(&state, &user, std::slice::from_ref(&device), query).await
}

async fn all_alarms<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
    Query(params): Query<AlarmParams>,
) -> Result<Json<AlarmPageDto>, ApiError> {
    let query = params.into_query()?;
    let devices: Vec<DeviceId> = state
        .access
        .devices_for(&user.id)
        .await?
        .iter()
        .cloned()
        .map(DeviceId)
        .collect();
    alarm_page(&state, &user, &devices, query).await
}

// ---- Login ----

const MAX_USER_NAME_LEN: usize = 128;
const MAX_PASSWORD_LEN: usize = 256;

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct LoginResponse {
    token: String,
    token_type: &'static str,
    expires_in_secs: u64,
    /// Só no login: a renovação devolve apenas o novo token de acesso.
    #[serde(skip_serializing_if = "Option::is_none")]
    refresh_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    refresh_expires_in_secs: Option<u64>,
}

#[derive(Deserialize)]
struct RefreshRequest {
    refresh_token: String,
}

/// Tamanho máximo aceito para um token no corpo.
const MAX_TOKEN_LEN: usize = 4096;

/// Troca usuário e senha da plataforma por um token de curta duração. Com o
/// login desligado (o padrão) a rota não existe: responde 404.
async fn login<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    body: axum::body::Bytes,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    // Com o login desligado nem o corpo é lido.
    let Some(login) = state.login.as_ref() else {
        return Err(ApiError::not_found());
    };
    let req: LoginRequest = serde_json::from_slice(&body).map_err(|_| {
        ApiError::bad_request("corpo inválido: esperava { \"username\", \"password\" }")
    })?;
    let username = req.username.trim();
    if username.is_empty()
        || username.len() > MAX_USER_NAME_LEN
        || username.chars().any(char::is_control)
    {
        return Err(ApiError::bad_request("usuário inválido"));
    }
    if req.password.is_empty() || req.password.len() > MAX_PASSWORD_LEN {
        return Err(ApiError::bad_request("senha inválida"));
    }

    login
        .attempts
        .check(&username.to_lowercase())
        .map_err(ApiError::quota_exceeded)?;

    let Some(user_id) = login
        .authenticator
        .authenticate(username, &req.password)
        .await?
    else {
        tracing::warn!("login recusado: credenciais incorretas");
        return Err(ApiError::invalid_credentials());
    };
    let token = login.issuer.issue(&user_id)?;
    let refresh_token = login.issuer.issue_refresh(&user_id)?;
    Ok((
        // O token não pode ficar em cache de proxy nem de navegador.
        [(header::CACHE_CONTROL, "no-store")],
        Json(LoginResponse {
            token,
            token_type: "Bearer",
            expires_in_secs: login.issuer.ttl().as_secs(),
            refresh_token: Some(refresh_token),
            refresh_expires_in_secs: Some(login.issuer.refresh_ttl().as_secs()),
        }),
    ))
}

/// Troca o token de renovação por um novo token de acesso, depois de conferir
/// na fonte que o usuário ainda existe. O token de renovação não muda: ao
/// expirar, o app faz login de novo. Com o login desligado responde 404.
async fn refresh<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    body: axum::body::Bytes,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let Some(login) = state.login.as_ref() else {
        return Err(ApiError::not_found());
    };
    let req: RefreshRequest = serde_json::from_slice(&body)
        .map_err(|_| ApiError::bad_request("corpo inválido: esperava { \"refresh_token\" }"))?;
    if req.refresh_token.is_empty() || req.refresh_token.len() > MAX_TOKEN_LEN {
        return Err(ApiError::unauthorized());
    }
    let user_id = state
        .verifier
        .verify_refresh(&req.refresh_token)
        .ok_or_else(ApiError::unauthorized)?;

    login
        .refresh_attempts
        .check(&user_id)
        .map_err(ApiError::quota_exceeded)?;

    if !login.authenticator.is_active(&user_id).await? {
        tracing::warn!("renovação recusada: usuário não está mais ativo na fonte");
        return Err(ApiError::unauthorized());
    }
    let token = login.issuer.issue(&user_id)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(LoginResponse {
            token,
            token_type: "Bearer",
            expires_in_secs: login.issuer.ttl().as_secs(),
            refresh_token: None,
            refresh_expires_in_secs: None,
        }),
    ))
}
