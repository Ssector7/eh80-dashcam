//! Formato JSON da API pública, separado dos tipos de domínio de propósito:
//! o contrato com o app não muda quando o domínio muda.

use serde::Serialize;

use crate::domain::{Alarm, AlarmSource, CommandStatus, DeviceSnapshot, DeviceStatus, PositionFix};

#[derive(Debug, Serialize)]
pub struct DeviceDto {
    pub device_id: String,
    pub name: String,
    pub status: &'static str,
    pub coordinates: Option<CoordinatesDto>,
    pub fix: &'static str,
    pub speed_kmh: Option<f64>,
    pub heading_deg: Option<f64>,
    pub altitude_m: Option<f64>,
    /// RFC 3339, em UTC.
    pub device_time: Option<String>,
    pub signal_quality: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct CoordinatesDto {
    pub latitude: f64,
    pub longitude: f64,
}

impl From<DeviceSnapshot> for DeviceDto {
    fn from(s: DeviceSnapshot) -> Self {
        Self {
            device_id: s.device_id.0,
            name: s.name,
            status: match s.status {
                DeviceStatus::Offline => "offline",
                DeviceStatus::Driving => "driving",
                DeviceStatus::Parked => "parked",
                DeviceStatus::NeverOnline => "never_online",
                DeviceStatus::Expired => "expired",
                DeviceStatus::Idling => "idling",
                DeviceStatus::Unknown(_) => "unknown",
            },
            coordinates: s.coordinates.map(|c| CoordinatesDto {
                latitude: c.latitude,
                longitude: c.longitude,
            }),
            fix: match s.fix {
                PositionFix::None => "none",
                PositionFix::Gnss => "gnss",
                PositionFix::Wifi => "wifi",
                PositionFix::MultiCell => "multi_cell",
                PositionFix::SingleCell => "single_cell",
                PositionFix::Unknown(_) => "unknown",
            },
            speed_kmh: s.speed_kmh,
            heading_deg: s.heading_deg,
            altitude_m: s.altitude_m,
            device_time: s.device_time.map(|t| t.to_rfc3339()),
            signal_quality: s.signal_quality,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AlarmDto {
    pub id: Option<String>,
    pub device_id: String,
    pub device_name: String,
    /// `general` ou `ai`.
    pub source: &'static str,
    pub kind_id: Option<i64>,
    pub kind: String,
    /// RFC 3339, em UTC.
    pub time: Option<String>,
    pub ended_at: Option<String>,
    pub duration: Option<String>,
    pub coordinates: Option<CoordinatesDto>,
    pub speed_kmh: Option<f64>,
    pub heading_deg: Option<f64>,
    pub image_url: Option<String>,
    pub video_url: Option<String>,
}

impl From<Alarm> for AlarmDto {
    fn from(a: Alarm) -> Self {
        Self {
            id: a.id,
            device_id: a.device_id.0,
            device_name: a.device_name,
            source: match a.source {
                AlarmSource::General => "general",
                AlarmSource::Ai => "ai",
            },
            kind_id: a.kind_id,
            kind: a.kind,
            time: a.time.map(|t| t.to_rfc3339()),
            ended_at: a.ended_at.map(|t| t.to_rfc3339()),
            duration: a.duration,
            coordinates: a.coordinates.map(|c| CoordinatesDto {
                latitude: c.latitude,
                longitude: c.longitude,
            }),
            speed_kmh: a.speed_kmh,
            heading_deg: a.heading_deg,
            image_url: a.image_url,
            video_url: a.video_url,
        }
    }
}

/// Página de alertas.
#[derive(Debug, Serialize)]
pub struct AlarmPageDto {
    pub items: Vec<AlarmDto>,
    pub page: u32,
    pub page_size: u32,
    pub total: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct CommandStatusDto {
    pub status: &'static str,
    pub reason: Option<String>,
}

impl From<CommandStatus> for CommandStatusDto {
    fn from(s: CommandStatus) -> Self {
        match s {
            CommandStatus::Pending => Self {
                status: "pending",
                reason: None,
            },
            CommandStatus::Succeeded => Self {
                status: "succeeded",
                reason: None,
            },
            CommandStatus::Failed(reason) => Self {
                status: "failed",
                reason: Some(reason),
            },
        }
    }
}
