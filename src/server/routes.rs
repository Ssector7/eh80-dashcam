//! Rotas HTTP. Tudo em `/api/v1` exige `Authorization: Bearer <token>`,
//! exceto o login.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use super::admin::is_valid_device_id;
use super::auth::{AuthUser, verify_password};
use super::dto::{CommandStatusDto, DeviceDto};
use super::error::ApiError;
use super::state::AppState;
use crate::domain::{CameraProvider, Command, CommandId, DeviceId};

pub fn router<P: CameraProvider + 'static>() -> Router<AppState<P>> {
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/auth/login", post(login::<P>))
        .route("/api/v1/devices", get(list_devices::<P>))
        .route("/api/v1/devices/{id}", get(get_device::<P>))
        .route("/api/v1/devices/{id}/commands", post(send_command::<P>))
        .route("/api/v1/devices/{id}/video", get(video_access::<P>))
        .route("/api/v1/commands/{id}", get(command_status::<P>))
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

// ---- Login ----

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct LoginResponse {
    token: String,
    token_type: &'static str,
    expires_in: u64,
}

async fn login<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    // Entradas absurdas nem chegam ao hash.
    if req.username.len() > 64 || req.password.len() > 256 {
        return Err(ApiError::unauthorized());
    }

    let user = state.db.find_user(req.username.trim()).await?;
    // Sem usuário, confere contra um hash qualquer para gastar o mesmo tempo.
    let hash = match &user {
        Some(u) => u.password_hash.clone(),
        None => (*state.dummy_hash).clone(),
    };
    let password = req.password;
    let password_ok = tokio::task::spawn_blocking(move || verify_password(&password, &hash))
        .await
        .unwrap_or(false);

    match user {
        Some(user) if password_ok => Ok(Json(LoginResponse {
            token: state.jwt.issue(user.id)?,
            token_type: "Bearer",
            expires_in: state.jwt.ttl().as_secs(),
        })),
        _ => Err(ApiError::unauthorized()),
    }
}

// ---- Câmeras ----

/// Confere que o usuário tem acesso à câmera. Sem acesso, responde 404 como
/// se ela não existisse, para não revelar quais IDs existem.
async fn require_device<P: CameraProvider + 'static>(
    state: &AppState<P>,
    user: AuthUser,
    device_id: &str,
) -> Result<DeviceId, ApiError> {
    if !is_valid_device_id(device_id) || !state.db.has_device(user.id, device_id).await? {
        return Err(ApiError::not_found());
    }
    Ok(DeviceId::new(device_id))
}

async fn list_devices<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
) -> Result<Json<Vec<DeviceDto>>, ApiError> {
    let ids: Vec<DeviceId> = state
        .db
        .user_devices(user.id)
        .await?
        .into_iter()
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
    let device = require_device(&state, user, &id).await?;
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
}

impl CommandRequest {
    fn into_command(self) -> Result<(Command, &'static str), ApiError> {
        match self {
            CommandRequest::Wake => Ok((Command::Wake, "wake")),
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
                Ok((
                    Command::Snapshot {
                        channel,
                        resolution,
                    },
                    "snapshot",
                ))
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
    let device = require_device(&state, user, &id).await?;
    let (command, kind) = req.into_command()?;

    let command_id = state.provider.send_command(&device, command).await?;
    state
        .db
        .record_command(&command_id.0, user.id, device.as_str(), kind)
        .await?;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandAccepted {
            command_id: command_id.0,
        }),
    ))
}

async fn command_status<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
    Path(id): Path<String>,
) -> Result<Json<CommandStatusDto>, ApiError> {
    // Só quem enviou o comando consulta o resultado.
    match state.db.command_owner(&id).await? {
        Some((owner, _)) if owner == user.id => {}
        _ => return Err(ApiError::not_found()),
    }
    let status = state.provider.command_status(&CommandId(id)).await?;
    Ok(Json(status.into()))
}

// ---- Vídeo ----

#[derive(Serialize)]
struct VideoAccessResponse {
    device_id: String,
    token: String,
    expires_in_secs: u64,
}

async fn video_access<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
    Path(id): Path<String>,
) -> Result<Json<VideoAccessResponse>, ApiError> {
    let device = require_device(&state, user, &id).await?;
    let access = state.provider.video_access().await?;
    Ok(Json(VideoAccessResponse {
        device_id: device.0,
        token: access.token,
        expires_in_secs: access.valid_for.as_secs(),
    }))
}
