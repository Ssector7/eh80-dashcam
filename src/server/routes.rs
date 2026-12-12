//! Rotas HTTP de leitura e acesso às câmeras. Tudo em `/api/v1` exige
//! `Authorization: Bearer <token>` emitido pela aplicação original.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use super::access::is_valid_device_id;
use super::dto::{CommandStatusDto, DeviceDto};
use super::error::ApiError;
use super::identity::AuthUser;
use super::state::AppState;
use crate::domain::{CameraProvider, Command, CommandId, DeviceId};

pub fn router<P: CameraProvider + 'static>() -> Router<AppState<P>> {
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/devices", get(list_devices::<P>))
        .route("/api/v1/devices/{id}", get(get_device::<P>))
        .route("/api/v1/devices/{id}/commands", post(send_command::<P>))
        .route("/api/v1/devices/{id}/video", get(video_access::<P>))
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
}

async fn video_access<P: CameraProvider + 'static>(
    State(state): State<AppState<P>>,
    user: AuthUser,
    Path(id): Path<String>,
) -> Result<Json<VideoAccessResponse>, ApiError> {
    let device = require_device(&state, &user, &id).await?;
    let access = state.provider.video_access().await?;
    Ok(Json(VideoAccessResponse {
        device_id: device.0,
        token: access.token,
        expires_in_secs: access.valid_for.as_secs(),
    }))
}
