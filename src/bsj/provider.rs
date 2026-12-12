//! `CameraProvider` sobre a API da plataforma BSJ.

use std::time::Duration;

use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::Value;

use super::{BsjClient, CommandDispatch, RealTimeDevice};
use crate::domain::{
    CameraProvider, Command, CommandId, CommandStatus, Coordinates, DeviceId, DeviceSnapshot,
    DeviceStatus, PositionFix, VideoAccess,
};
use crate::{Error, Result};

/// Validade do token temporário de vídeo, segundo a documentação.
const VIDEO_TOKEN_VALIDITY: Duration = Duration::from_secs(5 * 60);

impl CameraProvider for BsjClient {
    async fn snapshots(&self, devices: &[DeviceId]) -> Result<Vec<DeviceSnapshot>> {
        let ids: Vec<&str> = devices.iter().map(DeviceId::as_str).collect();
        let info = self.real_time_info(&ids).await?;
        Ok(info.list.into_iter().map(snapshot_from).collect())
    }

    async fn send_command(&self, device: &DeviceId, command: Command) -> Result<CommandId> {
        let id = device.as_str();
        let dispatch = match command {
            Command::Wake => self.wake_device(&[id]).await?,
            Command::Snapshot {
                channel,
                resolution,
            } => self.instant_shot(&[id], channel, resolution).await?,
        };
        command_id_from(id, dispatch)
    }

    async fn command_status(&self, command: &CommandId) -> Result<CommandStatus> {
        let result = self.command_result(&command.0).await?;
        Ok(match result.result.as_deref() {
            Some("SUCCESS") => CommandStatus::Succeeded,
            Some("FAIL") => CommandStatus::Failed(
                result
                    .fail_result
                    .as_ref()
                    .map(value_to_text)
                    .unwrap_or_else(|| "o dispositivo reportou falha".into()),
            ),
            _ => CommandStatus::Pending,
        })
    }

    async fn video_access(&self) -> Result<VideoAccess> {
        let token = self.av_sdk_temp_token().await?;
        Ok(VideoAccess {
            token: token.temp_tk,
            valid_for: VIDEO_TOKEN_VALIDITY,
        })
    }
}

fn snapshot_from(d: RealTimeDevice) -> DeviceSnapshot {
    let fix = match d.pos_state {
        Some(0) | None => PositionFix::None,
        Some(1) => PositionFix::Gnss,
        Some(2) => PositionFix::Wifi,
        Some(3) => PositionFix::MultiCell,
        Some(4) => PositionFix::SingleCell,
        Some(n) => PositionFix::Unknown(n),
    };
    let status = match d.vehicle_state {
        Some(0) => DeviceStatus::Offline,
        Some(1) => DeviceStatus::Driving,
        Some(2) => DeviceStatus::Parked,
        Some(3) => DeviceStatus::NeverOnline,
        Some(4) => DeviceStatus::Expired,
        Some(5) => DeviceStatus::Idling,
        Some(n) => DeviceStatus::Unknown(n),
        None => DeviceStatus::Unknown(-1),
    };
    let coordinates = match (d.lat, d.lon, fix) {
        (_, _, PositionFix::None) => None,
        (Some(latitude), Some(longitude), _) => Some(Coordinates {
            latitude,
            longitude,
        }),
        _ => None,
    };

    DeviceSnapshot {
        device_id: DeviceId(d.terminal_no.unwrap_or_default()),
        name: d.plate.unwrap_or_default(),
        status,
        coordinates,
        fix,
        speed_kmh: d.speed,
        heading_deg: d.direct,
        altitude_m: d.high,
        device_time: d.dev_time.as_deref().and_then(parse_platform_time),
        signal_quality: d.gsm_sin_mode,
    }
}

/// A plataforma usa `yyyy-MM-dd HH:mm:ss` em UTC.
fn parse_platform_time(s: &str) -> Option<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|n| n.and_utc())
}

fn command_id_from(device: &str, dispatch: CommandDispatch) -> Result<CommandId> {
    if let Some(no) = dispatch
        .success_list
        .iter()
        .find(|ok| ok.terminal_no == device)
        .and_then(|ok| ok.command_no.clone())
    {
        return Ok(CommandId(no));
    }

    let reason = dispatch
        .fail_list
        .iter()
        .find_map(|item| match item {
            Value::String(s) if s == device => Some("recusado pela plataforma".to_owned()),
            Value::Object(o)
                if o.get("terminalNo").map(value_to_text).as_deref() == Some(device) =>
            {
                o.get("failMsg").map(value_to_text)
            }
            _ => None,
        })
        .unwrap_or_else(|| "a plataforma não devolveu o identificador do comando".into());

    Err(Error::CommandRejected {
        device: device.to_owned(),
        reason,
    })
}

fn value_to_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
