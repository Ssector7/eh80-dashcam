//! `CameraProvider` sobre a API da plataforma BSJ.

use std::time::Duration;

use chrono::{DateTime, FixedOffset, NaiveDateTime, Utc};
use serde_json::Value;

use super::alarms::{
    device_time_to_utc, meaningful, parse_alarm_time, parse_lon_lat, valid_position,
};
use super::{AiEvent, AlarmRequest, BsjClient, CommandDispatch, GeneralAlarm, RealTimeDevice};
use crate::domain::{
    Alarm, AlarmPage, AlarmQuery, AlarmSource, CameraProvider, Command, CommandId, CommandStatus,
    Coordinates, DeviceId, DeviceSnapshot, DeviceStatus, PositionFix, VideoAccess,
};
use crate::{Error, Result};

/// Validade do token temporário de vídeo, segundo a documentação.
const VIDEO_TOKEN_VALIDITY: Duration = Duration::from_secs(5 * 60);

impl CameraProvider for BsjClient {
    async fn snapshots(&self, devices: &[DeviceId]) -> Result<Vec<DeviceSnapshot>> {
        let ids: Vec<&str> = devices.iter().map(DeviceId::as_str).collect();
        let info = self.real_time_info(&ids).await?;
        let offset = self.device_offset();
        Ok(info
            .list
            .into_iter()
            .map(|d| snapshot_from(d, offset))
            .collect())
    }

    async fn send_command(&self, device: &DeviceId, command: Command) -> Result<CommandId> {
        let id = device.as_str();
        let dispatch = match command {
            Command::Wake => self.wake_device(&[id]).await?,
            Command::Snapshot {
                channel,
                resolution,
            } => self.instant_shot(&[id], channel, resolution).await?,
            Command::ReportInterval {
                acc_on_secs,
                acc_off_secs,
            } => {
                self.report_interval(&[id], acc_on_secs, acc_off_secs)
                    .await?
            }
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

    async fn alarms(&self, devices: &[DeviceId], query: &AlarmQuery) -> Result<AlarmPage> {
        let device_ids: Vec<&str> = devices.iter().map(DeviceId::as_str).collect();
        let types = self.alarm_types().await?;
        let ids_of = |kinds: &[i64]| -> Vec<i64> {
            types
                .iter()
                .filter(|t| t.kind.is_some_and(|k| kinds.contains(&k)))
                .map(|t| t.id)
                .collect()
        };
        // Tipos 1 (vídeo) e 3 (geral) vêm em `getAlarmInfo`; 2, 4 e 5 (ADAS, DMS, BSD), nos eventos de IA.
        let general_ids = ids_of(&[1, 3]);
        let ai_ids = ids_of(&[2, 4, 5]);
        let request = |alarm_ids| alarm_request(&device_ids, alarm_ids, query);

        let want_general = query.source != Some(AlarmSource::Ai) && !general_ids.is_empty();
        // Os eventos de IA não têm "ativos": com `active` só vêm os alarmes comuns.
        let want_ai =
            !query.active && query.source != Some(AlarmSource::General) && !ai_ids.is_empty();
        let (general, ai) = tokio::join!(
            async {
                if want_general && query.active {
                    self.recent_alarms(&request(&general_ids)).await.map(Some)
                } else if want_general {
                    self.alarm_info(&request(&general_ids)).await.map(Some)
                } else {
                    Ok(None)
                }
            },
            async {
                if want_ai {
                    self.ai_events(&request(&ai_ids)).await.map(Some)
                } else {
                    Ok(None)
                }
            }
        );
        let (general, ai) = (general?, ai?);

        let offset = self.device_offset();
        let mut items = Vec::new();
        let mut total = 0_i64;
        if let Some(list) = general {
            total += list.total.unwrap_or(list.items.len() as i64);
            items.extend(
                list.items
                    .into_iter()
                    .map(|a| general_alarm_from(a, offset)),
            );
        }
        if let Some(list) = ai {
            total += list.total.unwrap_or(list.items.len() as i64);
            items.extend(list.items.into_iter().map(|e| ai_event_from(e, offset)));
        }
        // Mais recentes primeiro; sem hora legível vai para o fim.
        items.sort_by_key(|a| std::cmp::Reverse(a.time));
        Ok(AlarmPage {
            items,
            total: u64::try_from(total).ok(),
        })
    }
}

fn snapshot_from(d: RealTimeDevice, offset: FixedOffset) -> DeviceSnapshot {
    let fix = match d.pos_state {
        Some(0) | None => PositionFix::None,
        Some(1) => PositionFix::Gnss,
        Some(2) => PositionFix::Wifi,
        Some(3) => PositionFix::MultiCell,
        Some(4) => PositionFix::SingleCell,
        // 5 = desconhecido, segundo o fornecedor; códigos novos também caem aqui.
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
        device_time: d
            .dev_time
            .as_deref()
            .and_then(|s| parse_platform_time(s, offset)),
        signal_quality: d.gsm_sin_mode,
    }
}

fn alarm_request<'a>(
    device_ids: &'a [&'a str],
    alarm_ids: &'a [i64],
    query: &AlarmQuery,
) -> AlarmRequest<'a> {
    AlarmRequest {
        device_ids,
        alarm_ids,
        from: query.from,
        to: query.to,
        page: query.page,
        page_size: query.page_size,
    }
}

fn general_alarm_from(a: GeneralAlarm, offset: FixedOffset) -> Alarm {
    let position = a.lon_and_lat.as_deref().and_then(parse_lon_lat);
    Alarm {
        id: None,
        device_id: DeviceId(a.device_id.unwrap_or_default()),
        device_name: a.device_name.unwrap_or_default(),
        source: AlarmSource::General,
        kind_id: None,
        kind: a.alarm_type.unwrap_or_else(|| "unknown".into()),
        time: meaningful(a.start_time.as_deref()).and_then(|s| parse_alarm_time(s, offset)),
        ended_at: meaningful(a.end_time.as_deref()).and_then(|s| parse_alarm_time(s, offset)),
        duration: meaningful(a.time_of_duration.as_deref()).map(str::to_owned),
        coordinates: position.map(|(latitude, longitude)| Coordinates {
            latitude,
            longitude,
        }),
        speed_kmh: number(a.speed.as_deref()),
        heading_deg: number(a.direction.as_deref()),
        image_url: None,
        video_url: None,
    }
}

fn ai_event_from(e: AiEvent, offset: FixedOffset) -> Alarm {
    let position = number(e.lat.as_deref())
        .zip(number(e.lon.as_deref()))
        .and_then(|(lat, lon)| valid_position(lat, lon));
    Alarm {
        id: e.alarm_id,
        device_id: DeviceId(e.device_id.unwrap_or_default()),
        device_name: e.device_name.unwrap_or_default(),
        source: AlarmSource::Ai,
        kind_id: e.alarm_type.as_deref().and_then(|t| t.trim().parse().ok()),
        kind: e.alarm_name.unwrap_or_else(|| "unknown".into()),
        time: meaningful(e.alarm_time.as_deref()).and_then(|s| parse_alarm_time(s, offset)),
        ended_at: None,
        duration: meaningful(e.duration.as_deref()).map(str::to_owned),
        coordinates: position.map(|(latitude, longitude)| Coordinates {
            latitude,
            longitude,
        }),
        speed_kmh: number(e.speed.as_deref()),
        heading_deg: None,
        image_url: meaningful(e.image_path.as_deref()).map(str::to_owned),
        video_url: meaningful(e.avi_path.as_deref()).map(str::to_owned),
    }
}

fn number(s: Option<&str>) -> Option<f64> {
    meaningful(s)?.parse().ok().filter(|n: &f64| n.is_finite())
}

/// `devTime` vem como `yyyy-MM-dd HH:mm:ss`, sem fuso, na hora da câmera.
fn parse_platform_time(s: &str, offset: FixedOffset) -> Option<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .ok()
        .and_then(|n| device_time_to_utc(n, offset))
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
