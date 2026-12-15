//! Alarmes e eventos de IA.
//!
//! - `GET /alarm/getAlarmType`: tipos e IDs (as consultas exigem `ids`).
//! - `POST /alarm/getAlarmInfo`: alarmes comuns em um intervalo, sem os ativos.
//! - `POST /alarm/recentlyAdasList`: eventos de IA (ADAS, DMS, BSD).
//!
//! `getAlarmInfo` e `recentlyAdasList` aceitam 5 chamadas por minuto **por
//! usuário da chave**, e este servidor usa uma chave só. O limite vale então
//! para todos os usuários juntos, e por isso o cliente guarda um cache curto e
//! conta as chamadas: ao esgotar, devolve [`Error::Throttled`] sem ir à
//! plataforma.

use std::any::Any;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chrono::{DateTime, FixedOffset, NaiveDateTime, Utc};
use serde::Deserialize;

use super::BsjClient;
use super::serde_util::opt_string_or_number;
use crate::{Error, Result};

/// Formato de data da plataforma nas consultas e nos eventos de IA.
const TIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S";
/// Teto de entradas do cache de respostas.
const MAX_CACHE_ENTRIES: usize = 256;
/// Nome do endpoint de alarmes ativos e das últimas 24 h (janela fixa).
const ENDPOINT_RECENT: &str = "recentlyList";

/// Limites de chamadas aos alarmes.
#[derive(Debug, Clone, Copy)]
pub struct AlarmLimits {
    /// Chamadas permitidas por janela, em cada endpoint limitado.
    pub max_calls: u32,
    pub window: Duration,
    /// Quanto tempo uma resposta igual é reaproveitada. `ZERO` desliga.
    pub cache_ttl: Duration,
    /// Quanto tempo a lista de tipos de alarme é reaproveitada.
    pub types_ttl: Duration,
}

impl Default for AlarmLimits {
    fn default() -> Self {
        Self {
            max_calls: 5,
            window: Duration::from_secs(60),
            cache_ttl: Duration::from_secs(30),
            types_ttl: Duration::from_secs(60 * 60),
        }
    }
}

/// Um tipo de alarme de `GET /alarm/getAlarmType`.
#[derive(Debug, Clone, Deserialize)]
pub struct AlarmType {
    pub id: i64,
    pub label: Option<String>,
    /// 1 vídeo, 2 ADAS, 3 geral, 4 DMS, 5 BSD.
    #[serde(rename = "type")]
    pub kind: Option<i64>,
}

/// Um alarme comum (`getAlarmInfo`). A plataforma manda tudo como texto, e
/// `-` quer dizer "sem valor".
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralAlarm {
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub alarm_type: Option<String>,
    /// `yyyy-MM-dd HH:mm:ss` na hora da câmera. A documentação mostra o estilo
    /// do `Date.toString()` do Java (`Tue Oct 24 17:36:49 CST 2023`), também aceito.
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub speed: Option<String>,
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub direction: Option<String>,
    /// `"lon,lat"`.
    pub lon_and_lat: Option<String>,
    pub time_of_duration: Option<String>,
}

/// Um evento de IA (`recentlyAdasList`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiEvent {
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub alarm_id: Option<String>,
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub alarm_type: Option<String>,
    pub alarm_name: Option<String>,
    /// `yyyy-MM-dd HH:mm:ss`.
    pub alarm_time: Option<String>,
    pub avi_path: Option<String>,
    pub image_path: Option<String>,
    pub duration: Option<String>,
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub speed: Option<String>,
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub lon: Option<String>,
    #[serde(default, deserialize_with = "opt_string_or_number")]
    pub lat: Option<String>,
}

/// Itens de uma página e o `total` informado pela plataforma.
#[derive(Debug, Clone)]
pub struct AlarmList<T> {
    pub items: Vec<T>,
    pub total: Option<i64>,
}

/// Parâmetros de `getAlarmInfo` e `recentlyAdasList`.
#[derive(Debug, Clone, Copy)]
pub struct AlarmRequest<'a> {
    /// Device IDs.
    pub device_ids: &'a [&'a str],
    /// IDs de tipos de alarme (de `getAlarmType`).
    pub alarm_ids: &'a [i64],
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    /// Começa em 1.
    pub page: u32,
    pub page_size: u32,
}

impl AlarmRequest<'_> {
    fn body(&self, device_offset: FixedOffset) -> serde_json::Value {
        serde_json::json!({
            "ids": self.alarm_ids,
            "queryType": 1,
            "queryParams": self.device_ids,
            "startTime": self.from.with_timezone(&device_offset).format(TIME_FORMAT).to_string(),
            "endTime": self.to.with_timezone(&device_offset).format(TIME_FORMAT).to_string(),
            "pageNumber": self.page,
            "pageSize": self.page_size,
        })
    }

    /// Corpo de `recentlyList`: não tem intervalo, a janela é de 24 h fixas.
    fn recent_body(&self) -> serde_json::Value {
        serde_json::json!({
            "ids": self.alarm_ids,
            "queryType": 1,
            "queryParams": self.device_ids,
            "pageNumber": self.page,
            "pageSize": self.page_size,
        })
    }

    /// Chave do cache: tudo que muda a resposta, com os dispositivos em ordem.
    /// Os horários entram arredondados ao minuto, para pedidos feitos com
    /// segundos diferentes (o app mandando "agora") dividirem a mesma resposta.
    fn cache_key(&self, endpoint: &str) -> String {
        let mut devices = self.device_ids.to_vec();
        devices.sort_unstable();
        let mut ids = self.alarm_ids.to_vec();
        ids.sort_unstable();
        // `recentlyList` não tem intervalo: o horário não entra na chave.
        let range = if endpoint == ENDPOINT_RECENT {
            String::new()
        } else {
            format!(
                "{}|{}",
                self.from.timestamp().div_euclid(60),
                self.to.timestamp().div_euclid(60)
            )
        };
        format!(
            "{endpoint}|{devices:?}|{ids:?}|{range}|{}|{}",
            self.page, self.page_size
        )
    }
}

/// Resposta guardada e a hora em que chegou.
type CachedResponse = (Instant, Arc<dyn Any + Send + Sync>);

/// Limitador de chamadas, cache de respostas e cache dos tipos de alarme.
pub(super) struct AlarmGate {
    limits: AlarmLimits,
    calls: Mutex<HashMap<&'static str, VecDeque<Instant>>>,
    responses: Mutex<HashMap<String, CachedResponse>>,
    types: Mutex<Option<(Instant, Arc<Vec<AlarmType>>)>>,
}

impl AlarmGate {
    pub(super) fn new(limits: AlarmLimits) -> Self {
        Self {
            limits,
            calls: Mutex::default(),
            responses: Mutex::default(),
            types: Mutex::default(),
        }
    }

    /// Reserva uma chamada ao endpoint ou diz quanto falta para poder chamar.
    fn acquire(&self, endpoint: &'static str) -> std::result::Result<(), Duration> {
        let now = Instant::now();
        let mut calls = lock(&self.calls);
        let queue = calls.entry(endpoint).or_default();
        while queue
            .front()
            .is_some_and(|t| now.duration_since(*t) >= self.limits.window)
        {
            queue.pop_front();
        }
        if queue.len() >= self.limits.max_calls as usize {
            let oldest = *queue.front().expect("fila cheia não é vazia");
            return Err(self
                .limits
                .window
                .saturating_sub(now.duration_since(oldest)));
        }
        queue.push_back(now);
        Ok(())
    }

    fn cached<T: Clone + 'static>(&self, key: &str) -> Option<T> {
        let responses = lock(&self.responses);
        let (at, value) = responses.get(key)?;
        if at.elapsed() >= self.limits.cache_ttl {
            return None;
        }
        value.downcast_ref::<T>().cloned()
    }

    fn store<T: Clone + Send + Sync + 'static>(&self, key: String, value: &T) {
        if self.limits.cache_ttl.is_zero() {
            return;
        }
        let mut responses = lock(&self.responses);
        let ttl = self.limits.cache_ttl;
        responses.retain(|_, (at, _)| at.elapsed() < ttl);
        if responses.len() >= MAX_CACHE_ENTRIES {
            responses.clear();
        }
        responses.insert(key, (Instant::now(), Arc::new(value.clone())));
    }
}

/// Os dados protegidos continuam válidos se outra tarefa der pânico.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl BsjClient {
    /// Tipos de alarme da plataforma, em cache (mudam raramente).
    pub async fn alarm_types(&self) -> Result<Arc<Vec<AlarmType>>> {
        let ttl = self.alarms.limits.types_ttl;
        if let Some((at, list)) = lock(&self.alarms.types).as_ref()
            && at.elapsed() < ttl
        {
            return Ok(Arc::clone(list));
        }
        let list: Vec<AlarmType> = self
            .get("/alarm/getAlarmType", &[("type", "0".to_owned())])
            .await?;
        let list = Arc::new(list);
        *lock(&self.alarms.types) = Some((Instant::now(), Arc::clone(&list)));
        Ok(list)
    }

    /// Alarmes comuns em um intervalo (`POST /alarm/getAlarmInfo`).
    ///
    /// Limitado a `max_calls` por janela, com cache curto.
    pub async fn alarm_info(&self, req: &AlarmRequest<'_>) -> Result<AlarmList<GeneralAlarm>> {
        self.limited("getAlarmInfo", req, || async {
            let (items, total) = self
                .post_list("/alarm/getAlarmInfo", &req.body(self.device_offset()))
                .await?;
            Ok(AlarmList { items, total })
        })
        .await
    }

    /// Alarmes das últimas 24 h, **incluindo os ativos** (`POST /alarm/recentlyList`).
    /// `from` e `to` do pedido são ignorados.
    ///
    /// A plataforma não documenta limite para este endpoint; ele passa pelo mesmo
    /// contador e cache dos outros, por precaução.
    pub async fn recent_alarms(&self, req: &AlarmRequest<'_>) -> Result<AlarmList<GeneralAlarm>> {
        self.limited(ENDPOINT_RECENT, req, || async {
            let (items, total) = self
                .post_list("/alarm/recentlyList", &req.recent_body())
                .await?;
            Ok(AlarmList { items, total })
        })
        .await
    }

    /// Eventos de IA em um intervalo (`POST /alarm/recentlyAdasList`).
    ///
    /// Limitado a `max_calls` por janela, com cache curto.
    pub async fn ai_events(&self, req: &AlarmRequest<'_>) -> Result<AlarmList<AiEvent>> {
        self.limited("recentlyAdasList", req, || async {
            let (items, total) = self
                .post_list("/alarm/recentlyAdasList", &req.body(self.device_offset()))
                .await?;
            Ok(AlarmList { items, total })
        })
        .await
    }

    async fn limited<T, F, Fut>(
        &self,
        endpoint: &'static str,
        req: &AlarmRequest<'_>,
        fetch: F,
    ) -> Result<AlarmList<T>>
    where
        T: Clone + Send + Sync + 'static,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<AlarmList<T>>>,
    {
        let key = req.cache_key(endpoint);
        if let Some(hit) = self.alarms.cached::<AlarmList<T>>(&key) {
            return Ok(hit);
        }
        // A chamada conta mesmo se falhar: a plataforma também conta.
        self.alarms
            .acquire(endpoint)
            .map_err(|retry_after| Error::Throttled { retry_after })?;
        let list = fetch().await?;
        self.alarms.store(key, &list);
        Ok(list)
    }
}

// ---- Leitura dos textos da plataforma ----

/// `"-"` e texto vazio querem dizer "sem valor".
pub(super) fn meaningful(s: Option<&str>) -> Option<&str> {
    s.map(str::trim).filter(|s| !s.is_empty() && *s != "-")
}

/// Aceita `yyyy-MM-dd HH:mm:ss`, no fuso da câmera (`device_offset`), e o estilo do Java
/// (`Tue Oct 24 17:36:49 CST 2023`).
///
/// A API real devolve o formato simples, na hora da câmera (confirmado com um
/// alarme real; ver docs/platform-api.md). O estilo do Java só aparece na
/// documentação e fica aceito por precaução: o fuso vem abreviado e é ambíguo.
/// `UTC`, `GMT` e `Z` valem zero, `CST` é lido como o horário da China (UTC+8)
/// e qualquer outro fuso devolve `None`, para não mostrar hora errada.
pub(super) fn parse_alarm_time(s: &str, device_offset: FixedOffset) -> Option<DateTime<Utc>> {
    let s = s.trim();
    if let Ok(n) = NaiveDateTime::parse_from_str(s, TIME_FORMAT) {
        return device_time_to_utc(n, device_offset);
    }
    let parts: Vec<&str> = s.split_whitespace().collect();
    let [_weekday, month, day, time, zone, year] = parts.as_slice() else {
        return None;
    };
    let offset_secs: i64 = match *zone {
        "UTC" | "GMT" | "Z" => 0,
        "CST" => 8 * 3600,
        _ => return None,
    };
    let naive =
        NaiveDateTime::parse_from_str(&format!("{month} {day} {time} {year}"), "%b %d %H:%M:%S %Y")
            .ok()?;
    Some(naive.and_utc() - chrono::Duration::seconds(offset_secs))
}

/// Hora sem fuso, no fuso da câmera, para UTC. Também usada em `devTime`.
pub(super) fn device_time_to_utc(
    naive: NaiveDateTime,
    device_offset: FixedOffset,
) -> Option<DateTime<Utc>> {
    // Fuso fixo: a hora local é sempre única.
    naive
        .and_local_timezone(device_offset)
        .single()
        .map(|t| t.with_timezone(&Utc))
}

/// `"lon,lat"` para `(latitude, longitude)`. Zero e zero é "sem posição".
pub(super) fn parse_lon_lat(s: &str) -> Option<(f64, f64)> {
    let (lon, lat) = s.split_once(',')?;
    valid_position(lat.trim().parse().ok()?, lon.trim().parse().ok()?)
}

/// Confere o intervalo e descarta 0,0 (o que os dispositivos mandam sem posição).
pub(super) fn valid_position(lat: f64, lon: f64) -> Option<(f64, f64)> {
    let in_range = (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
    (in_range && !(lat == 0.0 && lon == 0.0)).then_some((lat, lon))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    fn brasilia() -> FixedOffset {
        FixedOffset::west_opt(3 * 3600).unwrap()
    }

    #[test]
    fn le_data_do_java_e_data_simples() {
        let simples = parse_alarm_time("2023-10-25 11:02:02", utc()).unwrap();
        assert_eq!(simples.to_rfc3339(), "2023-10-25T11:02:02+00:00");

        let java = parse_alarm_time("Tue Oct 24 17:36:49 CST 2023", utc()).unwrap();
        assert_eq!(java.to_rfc3339(), "2023-10-24T09:36:49+00:00");

        let utc = parse_alarm_time("Tue Oct 24 17:36:49 UTC 2023", utc()).unwrap();
        assert_eq!(utc.to_rfc3339(), "2023-10-24T17:36:49+00:00");
    }

    #[test]
    fn data_simples_usa_o_fuso_da_camera() {
        // Alarme real com a câmera em Brasília: 21:21 local é 00:21 UTC do dia seguinte.
        let t = parse_alarm_time("2026-12-14 21:21:26", brasilia()).unwrap();
        assert_eq!(t.to_rfc3339(), "2026-12-15T00:21:26+00:00");

        // Data com fuso explícito ignora o fuso da câmera.
        let java = parse_alarm_time("Tue Oct 24 17:36:49 UTC 2023", brasilia()).unwrap();
        assert_eq!(java.to_rfc3339(), "2023-10-24T17:36:49+00:00");
    }

    #[test]
    fn consulta_envia_o_intervalo_no_fuso_da_camera() {
        let from = DateTime::parse_from_rfc3339("2026-12-15T00:00:00Z")
            .unwrap()
            .to_utc();
        let to = DateTime::parse_from_rfc3339("2026-12-15T03:00:00Z")
            .unwrap()
            .to_utc();
        let req = AlarmRequest {
            device_ids: &["1"],
            alarm_ids: &[1],
            from,
            to,
            page: 1,
            page_size: 50,
        };
        let body = req.body(brasilia());
        assert_eq!(body["startTime"], "2026-12-14 21:00:00");
        assert_eq!(body["endTime"], "2026-12-15 00:00:00");
    }

    #[test]
    fn data_ilegivel_ou_de_fuso_desconhecido_vira_none() {
        for s in ["-", "", "ontem", "Tue Oct 24 17:36:49 PST 2023"] {
            assert!(parse_alarm_time(s, utc()).is_none(), "{s}");
        }
    }

    #[test]
    fn posicao_invalida_ou_zerada_vira_none() {
        assert_eq!(parse_lon_lat("111.4,43.1"), Some((43.1, 111.4)));
        for s in ["0.0,0.0", "-", "abc,1", "200,10", "10,95"] {
            assert!(parse_lon_lat(s).is_none(), "{s}");
        }
    }
}
