//! Tipos de domínio do projeto, independentes da plataforma BSJ.
//!
//! O app e a API pública só devem conhecer estes tipos.

use std::future::Future;
use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::Result;

/// Identificador do dispositivo (Device ID, o `terminalNo` da plataforma).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeviceId(pub String);

impl DeviceId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Estado geral do dispositivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceStatus {
    Offline,
    Driving,
    Parked,
    NeverOnline,
    Expired,
    Idling,
    /// Código que este projeto ainda não conhece.
    Unknown(i64),
}

/// Como a posição foi obtida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionFix {
    None,
    Gnss,
    Wifi,
    MultiCell,
    SingleCell,
    /// Origem desconhecida. A plataforma usa `posState = 5` para isso
    /// (confirmado pelo fornecedor); códigos fora da tabela também caem aqui.
    Unknown(i64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coordinates {
    pub latitude: f64,
    pub longitude: f64,
}

/// Retrato do dispositivo no momento da consulta.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceSnapshot {
    pub device_id: DeviceId,
    pub name: String,
    pub status: DeviceStatus,
    /// `None` quando o dispositivo ainda não tem posição.
    pub coordinates: Option<Coordinates>,
    pub fix: PositionFix,
    pub speed_kmh: Option<f64>,
    pub heading_deg: Option<f64>,
    pub altitude_m: Option<f64>,
    /// Hora do dispositivo, em UTC.
    pub device_time: Option<DateTime<Utc>>,
    /// Sinal de celular (0 a 3 na plataforma), quando informado.
    pub signal_quality: Option<i64>,
}

/// Comandos que o app pode mandar à câmera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Acorda o dispositivo (necessário antes de vídeo, no modo AOV).
    Wake,
    /// Tira uma foto agora. Canal de 0 a 16 e resolução de 1 a 8.
    Snapshot { channel: u8, resolution: u8 },
    /// Intervalo de envio de posição, em segundos, com a ignição ligada e
    /// desligada. `0` desliga o envio naquele estado; senão de 3 a 10.800.
    ReportInterval { acc_on_secs: u32, acc_off_secs: u32 },
}

/// Identificador de um comando já enviado.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommandId(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandStatus {
    /// O dispositivo ainda não respondeu.
    Pending,
    Succeeded,
    Failed(String),
}

/// Credencial de curta duração para o player de vídeo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoAccess {
    pub token: String,
    pub valid_for: Duration,
}

/// De onde veio o alerta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmSource {
    /// Alarme comum do dispositivo (excesso de velocidade, bateria etc.).
    General,
    /// Evento de IA: ADAS, DMS ou BSD, normalmente com foto ou vídeo.
    Ai,
}

/// Um alerta de uma câmera.
#[derive(Debug, Clone, PartialEq)]
pub struct Alarm {
    /// Identificador na fonte, quando ela informa (eventos de IA).
    pub id: Option<String>,
    pub device_id: DeviceId,
    pub device_name: String,
    pub source: AlarmSource,
    /// Código do tipo de alarme na fonte, quando conhecido.
    pub kind_id: Option<i64>,
    /// Nome do tipo de alarme, no idioma da fonte.
    pub kind: String,
    /// Hora em que começou, em UTC. `None` se a fonte não deu uma hora legível.
    pub time: Option<DateTime<Utc>>,
    /// Hora em que terminou. `None` se não terminou ou não foi informada.
    pub ended_at: Option<DateTime<Utc>>,
    /// Duração como a fonte informou (texto livre).
    pub duration: Option<String>,
    pub coordinates: Option<Coordinates>,
    pub speed_kmh: Option<f64>,
    pub heading_deg: Option<f64>,
    pub image_url: Option<String>,
    pub video_url: Option<String>,
}

/// Filtro de uma consulta de alertas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmQuery {
    /// Ignorados com `active`.
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    /// `None` traz todas as origens.
    pub source: Option<AlarmSource>,
    /// Só alarmes comuns das últimas 24 h, **incluindo os ainda ativos** (sem
    /// fim). A janela é fixa na fonte, então `from` e `to` não valem. Eventos de
    /// IA não entram: com `source` `Ai`, a página vem vazia.
    pub active: bool,
    /// Começa em 1.
    pub page: u32,
    /// Tamanho da página, **por origem**: com todas as origens, uma página
    /// pode trazer até o dobro.
    pub page_size: u32,
}

/// Uma página de alertas, do mais recente para o mais antigo.
#[derive(Debug, Clone, PartialEq)]
pub struct AlarmPage {
    pub items: Vec<Alarm>,
    /// Total de alertas no intervalo (somando as origens), se a fonte informar.
    pub total: Option<u64>,
}

/// Fonte de dados da câmera.
///
/// Fase 1: a plataforma BSJ ([`crate::bsj::BsjClient`]).
/// Fase 2: servidor JT808/JT1078 próprio.
pub trait CameraProvider: Send + Sync {
    /// Estado atual de um ou mais dispositivos.
    fn snapshots(
        &self,
        devices: &[DeviceId],
    ) -> impl Future<Output = Result<Vec<DeviceSnapshot>>> + Send;

    /// Envia um comando e devolve o identificador para acompanhar o resultado.
    fn send_command(
        &self,
        device: &DeviceId,
        command: Command,
    ) -> impl Future<Output = Result<CommandId>> + Send;

    /// Consulta o resultado de um comando enviado antes.
    fn command_status(
        &self,
        command: &CommandId,
    ) -> impl Future<Output = Result<CommandStatus>> + Send;

    /// Credencial temporária para o player de vídeo.
    fn video_access(&self) -> impl Future<Output = Result<VideoAccess>> + Send;

    /// Alertas de um conjunto de câmeras em um intervalo, mais recentes primeiro.
    ///
    /// O chamador garante que `devices` não está vazio.
    fn alarms(
        &self,
        devices: &[DeviceId],
        query: &AlarmQuery,
    ) -> impl Future<Output = Result<AlarmPage>> + Send;
}
