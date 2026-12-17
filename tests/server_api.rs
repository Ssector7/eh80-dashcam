use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use eh80_camera::domain::{
    Alarm, AlarmPage, AlarmQuery, AlarmSource, CameraProvider, Command, CommandId, CommandStatus,
    Coordinates, DeviceId, DeviceSnapshot, DeviceStatus, PositionFix, VideoAccess,
};
use eh80_camera::server::access::{BoxFuture, DeviceAccess};
use eh80_camera::server::config::AuthConfig;
use eh80_camera::server::identity::TokenVerifier;
use eh80_camera::server::login::{Authenticator, LoginService, TokenIssuer};
use eh80_camera::server::quota::QuotaConfig;
use eh80_camera::server::{AppState, router};
use eh80_camera::{Error, Result};
use http_body_util::BodyExt;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use tower::ServiceExt;

const SECRET: &str = "segredo-de-teste-com-mais-de-32-caracteres";

/// Provedor falso: devolve dados fixos, registra o que foi pedido e pode falhar.
#[derive(Default)]
struct FakeProvider {
    requested: Mutex<Vec<Vec<String>>>,
    commands: Mutex<Vec<(String, Command)>>,
    alarm_requests: Mutex<Vec<(Vec<String>, AlarmQuery)>>,
    /// 0 = normal, 1 = limite da plataforma, 2 = chave inválida, 3 = limite local.
    failure: AtomicU8,
}

impl FakeProvider {
    fn check(&self) -> Result<()> {
        match self.failure.load(Ordering::SeqCst) {
            1 => Err(Error::RateLimited("too frequently".into())),
            3 => Err(Error::Throttled {
                retry_after: Duration::from_secs(42),
            }),
            2 => Err(Error::InvalidKey("segredo-interno-da-plataforma".into())),
            _ => Ok(()),
        }
    }
}

impl CameraProvider for FakeProvider {
    async fn snapshots(&self, devices: &[DeviceId]) -> Result<Vec<DeviceSnapshot>> {
        self.check()?;
        self.requested
            .lock()
            .unwrap()
            .push(devices.iter().map(|d| d.0.clone()).collect());
        Ok(devices
            .iter()
            .map(|d| DeviceSnapshot {
                device_id: d.clone(),
                name: format!("cam-{}", d.0),
                status: DeviceStatus::Parked,
                coordinates: Some(Coordinates {
                    latitude: -23.55,
                    longitude: -46.63,
                }),
                fix: PositionFix::Gnss,
                speed_kmh: Some(0.0),
                heading_deg: Some(90.0),
                altitude_m: None,
                device_time: None,
                signal_quality: Some(3),
            })
            .collect())
    }

    async fn send_command(&self, device: &DeviceId, command: Command) -> Result<CommandId> {
        self.check()?;
        self.commands
            .lock()
            .unwrap()
            .push((device.0.clone(), command));
        Ok(CommandId(format!(
            "cmd-{}",
            self.commands.lock().unwrap().len()
        )))
    }

    async fn command_status(&self, _command: &CommandId) -> Result<CommandStatus> {
        self.check()?;
        Ok(CommandStatus::Succeeded)
    }

    async fn video_access(&self) -> Result<VideoAccess> {
        self.check()?;
        Ok(VideoAccess {
            token: "t0k3n".into(),
            valid_for: Duration::from_secs(300),
        })
    }

    async fn alarms(&self, devices: &[DeviceId], query: &AlarmQuery) -> Result<AlarmPage> {
        self.check()?;
        self.alarm_requests
            .lock()
            .unwrap()
            .push((devices.iter().map(|d| d.0.clone()).collect(), query.clone()));
        let items: Vec<Alarm> = devices
            .iter()
            .map(|d| Alarm {
                id: Some(format!("a-{}", d.0)),
                device_id: d.clone(),
                device_name: format!("cam-{}", d.0),
                source: AlarmSource::Ai,
                kind_id: Some(207),
                kind: "Road Departure".into(),
                time: Some(query.to),
                ended_at: None,
                duration: Some("0s".into()),
                coordinates: Some(Coordinates {
                    latitude: -23.55,
                    longitude: -46.63,
                }),
                speed_kmh: Some(47.0),
                heading_deg: None,
                image_url: None,
                video_url: None,
            })
            .collect();
        Ok(AlarmPage {
            total: Some(items.len() as u64),
            items,
        })
    }
}

/// Autenticador falso: com a senha `s3nha!`, `ana` é o usuário `rafa`, `bia` é
/// `inativo` e `cai` é `instavel`. A senha `queda` simula falha da fonte.
struct FakeAuthenticator;

impl Authenticator for FakeAuthenticator {
    fn authenticate<'a>(
        &'a self,
        user_name: &'a str,
        password: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(async move {
            if password == "queda" {
                return Err(Error::Access("segredo-interno-da-plataforma".into()));
            }
            let id = match (user_name, password) {
                ("ana", "s3nha!") => "rafa",
                ("bia", "s3nha!") => "inativo",
                ("cai", "s3nha!") => "instavel",
                _ => return Ok(None),
            };
            Ok(Some(id.to_owned()))
        })
    }

    /// `inativo` foi desativado na fonte depois do login; com `instavel` a fonte falha.
    fn is_active<'a>(&'a self, user_id: &'a str) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move {
            match user_id {
                "instavel" => Err(Error::Access("segredo-interno-da-plataforma".into())),
                id => Ok(id != "inativo"),
            }
        })
    }
}

/// Permissões falsas: o que a plataforma responderia.
#[derive(Default)]
struct FakeAccess {
    devices: Mutex<HashMap<String, Vec<String>>>,
    fail: AtomicU8,
}

impl DeviceAccess for FakeAccess {
    fn devices_for<'a>(&'a self, user_id: &'a str) -> BoxFuture<'a, Result<Arc<Vec<String>>>> {
        Box::pin(async move {
            if self.fail.load(Ordering::SeqCst) == 1 {
                return Err(Error::Access("segredo-interno-da-aplicacao".into()));
            }
            let mut ids = self
                .devices
                .lock()
                .unwrap()
                .get(user_id)
                .cloned()
                .unwrap_or_default();
            ids.sort();
            Ok(Arc::new(ids))
        })
    }
}

struct App {
    router: Router,
    state: AppState<FakeProvider>,
    access: Arc<FakeAccess>,
}

/// Compartilha o `FakeAccess` com o estado, para o teste poder alterá-lo.
struct SharedAccess(Arc<FakeAccess>);

impl DeviceAccess for SharedAccess {
    fn devices_for<'a>(&'a self, user_id: &'a str) -> BoxFuture<'a, Result<Arc<Vec<String>>>> {
        self.0.devices_for(user_id)
    }
}

fn verifier() -> TokenVerifier {
    TokenVerifier::new(&AuthConfig {
        algorithm: Algorithm::HS256,
        key: SECRET.into(),
        issuer: None,
        audience: None,
        previous_key: None,
        not_before: None,
    })
    .unwrap()
}

async fn app() -> App {
    app_with_quota(QuotaConfig::default()).await
}

async fn app_with_quota(quota: QuotaConfig) -> App {
    let access = Arc::new(FakeAccess::default());
    let state = AppState::new(
        Arc::new(FakeProvider::default()),
        verifier(),
        SharedAccess(Arc::clone(&access)),
    )
    .with_alarm_quota(quota);
    App {
        router: router(state.clone()),
        state,
        access,
    }
}

/// Token assinado com a chave do servidor, como um emissor externo o faria.
fn mint(secret: &str, sub: &str, ttl_secs: i64) -> String {
    let now = chrono::Utc::now().timestamp();
    encode(
        &Header::new(Algorithm::HS256),
        &json!({ "sub": sub, "iat": now, "exp": now + ttl_secs }),
        &EncodingKey::from_secret(secret.as_bytes()).unwrap(),
    )
    .unwrap()
}

impl App {
    async fn call(&self, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Value) {
        let resp = self.router.clone().oneshot(req).await.unwrap();
        let (parts, body) = resp.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (parts.status, parts.headers, json)
    }

    /// Define as câmeras que a plataforma diz que o usuário tem.
    async fn user(&self, name: &str, devices: &[&str]) {
        self.access.devices.lock().unwrap().insert(
            name.to_owned(),
            devices.iter().map(|d| (*d).to_owned()).collect(),
        );
    }

    /// Token do usuário, assinado direto com a chave (sem passar pelo login).
    async fn login(&self, name: &str) -> String {
        mint(SECRET, name, 3600)
    }
}

fn json_request(method: &str, uri: &str, token: Option<&str>, body: Value) -> Request<Body> {
    let mut b = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(t) = token {
        b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    b.body(Body::from(body.to_string())).unwrap()
}

fn get(uri: &str, token: Option<&str>) -> Request<Body> {
    let mut b = Request::builder().method("GET").uri(uri);
    if let Some(t) = token {
        b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    b.body(Body::empty()).unwrap()
}

// ---- Saúde e autenticação ----

#[tokio::test]
async fn health_nao_exige_token() {
    let app = app().await;
    let (status, _, body) = app.call(get("/health", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn token_assinado_com_a_chave_da_acesso() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    let (status, ..) = app.call(get("/api/v1/devices", Some(&token))).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn rotas_protegidas_exigem_token_valido() {
    let app = app().await;
    for token in [None, Some("lixo"), Some("")] {
        let (status, _, body) = app.call(get("/api/v1/devices", token)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "token {token:?}");
        assert_eq!(body["error"]["code"], "unauthorized");
    }
}

#[tokio::test]
async fn token_de_outro_segredo_e_recusado() {
    let app = app().await;
    let outro = mint("outro-segredo-diferente-com-32-caracteres!", "rafa", 60);
    let (status, ..) = app.call(get("/api/v1/devices", Some(&outro))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn token_expirado_e_recusado() {
    let app = app().await;
    let token = mint(SECRET, "rafa", -3600);
    let (status, ..) = app.call(get("/api/v1/devices", Some(&token))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

// ---- Escopo: sem cadastro de usuários nem de câmeras ----

#[tokio::test]
async fn nao_ha_rotas_de_cadastro() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    for (method, uri) in [
        ("POST", "/api/v1/users"),
        ("PUT", "/api/v1/users/rafa"),
        ("POST", "/api/v1/vehicles"),
        ("POST", "/api/v1/devices"),
        ("PUT", "/api/v1/devices/111"),
        ("DELETE", "/api/v1/devices/111"),
    ] {
        let (status, ..) = app
            .call(json_request(method, uri, Some(&token), json!({})))
            .await;
        assert!(
            status == StatusCode::NOT_FOUND || status == StatusCode::METHOD_NOT_ALLOWED,
            "{method} {uri} respondeu {status}"
        );
    }
}

// ---- Permissões vindas da plataforma ----

#[tokio::test]
async fn permissoes_mudam_sem_reiniciar_o_servidor() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;
    let (status, ..) = app.call(get("/api/v1/devices/111", Some(&token))).await;
    assert_eq!(status, StatusCode::OK);

    app.user("rafa", &[]).await; // a plataforma revogou o acesso
    let (status, ..) = app.call(get("/api/v1/devices/111", Some(&token))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn falha_ao_consultar_permissoes_vira_502_sem_vazar_detalhes() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;
    app.access.fail.store(1, Ordering::SeqCst);

    for uri in ["/api/v1/devices", "/api/v1/devices/111"] {
        let (status, _, body) = app.call(get(uri, Some(&token))).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{uri}");
        assert_eq!(body["error"]["code"], "access_error");
        assert!(!body.to_string().contains("segredo-interno"), "{body}");
    }
    assert!(app.state.provider.requested.lock().unwrap().is_empty());
}

// ---- Câmeras e controle de acesso ----

#[tokio::test]
async fn lista_so_as_cameras_do_usuario() {
    let app = app().await;
    app.user("rafa", &["111", "222"]).await;
    app.user("ana", &["333"]).await;
    let token = app.login("rafa").await;

    let (status, _, body) = app.call(get("/api/v1/devices", Some(&token))).await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["device_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["111", "222"]);
    // a plataforma só recebeu as câmeras do Rafa
    assert_eq!(
        app.state.provider.requested.lock().unwrap()[0],
        ["111", "222"]
    );
}

#[tokio::test]
async fn usuario_sem_cameras_recebe_lista_vazia_sem_chamar_a_plataforma() {
    let app = app().await;
    app.user("rafa", &[]).await;
    let token = app.login("rafa").await;

    let (status, _, body) = app.call(get("/api/v1/devices", Some(&token))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));
    assert!(app.state.provider.requested.lock().unwrap().is_empty());
}

#[tokio::test]
async fn camera_traduz_o_estado_para_json() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    let (status, _, body) = app.call(get("/api/v1/devices/111", Some(&token))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["name"], "cam-111");
    assert_eq!(body["status"], "parked");
    assert_eq!(body["fix"], "gnss");
    assert_eq!(body["coordinates"]["latitude"], -23.55);
    assert_eq!(body["signal_quality"], 3);
}

#[tokio::test]
async fn camera_de_outro_usuario_responde_404() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    app.user("ana", &["333"]).await;
    let token = app.login("rafa").await;

    for uri in [
        "/api/v1/devices/333",
        "/api/v1/devices/333/video",
        "/api/v1/devices/999",
    ] {
        let (status, ..) = app.call(get(uri, Some(&token))).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    let (status, ..) = app
        .call(json_request(
            "POST",
            "/api/v1/devices/333/commands",
            Some(&token),
            json!({ "command": "wake" }),
        ))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(app.state.provider.commands.lock().unwrap().is_empty());
}

// ---- Comandos ----

#[tokio::test]
async fn envia_comando_e_consulta_o_resultado() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    let (status, _, body) = app
        .call(json_request(
            "POST",
            "/api/v1/devices/111/commands",
            Some(&token),
            json!({ "command": "wake" }),
        ))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let id = body["command_id"].as_str().unwrap().to_owned();
    assert_eq!(
        app.state.provider.commands.lock().unwrap()[0],
        ("111".to_owned(), Command::Wake)
    );

    let (status, _, body) = app
        .call(get(
            &format!("/api/v1/devices/111/commands/{id}"),
            Some(&token),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "succeeded");
}

#[tokio::test]
async fn resultado_do_comando_exige_acesso_a_camera() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    app.user("ana", &["333"]).await; // outra câmera
    let rafa = app.login("rafa").await;
    let ana = app.login("ana").await;

    let (_, _, body) = app
        .call(json_request(
            "POST",
            "/api/v1/devices/111/commands",
            Some(&rafa),
            json!({ "command": "wake" }),
        ))
        .await;
    let id = body["command_id"].as_str().unwrap();

    // quem não tem a câmera da rota não consulta
    let (status, ..) = app
        .call(get(
            &format!("/api/v1/devices/111/commands/{id}"),
            Some(&ana),
        ))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // IDs de comando com caracteres estranhos nem chegam à plataforma
    for ruim in ["a%2Fb", "x.y", "a%20b", "%3Bdrop"] {
        let (status, ..) = app
            .call(get(
                &format!("/api/v1/devices/111/commands/{ruim}"),
                Some(&rafa),
            ))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{ruim}");
    }
}

#[tokio::test]
async fn foto_usa_padroes_e_valida_limites() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;
    let post =
        |body: Value| json_request("POST", "/api/v1/devices/111/commands", Some(&token), body);

    let (status, ..) = app.call(post(json!({ "command": "snapshot" }))).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        app.state.provider.commands.lock().unwrap()[0].1,
        Command::Snapshot {
            channel: 1,
            resolution: 1
        }
    );

    for body in [
        json!({ "command": "snapshot", "channel": 17 }),
        json!({ "command": "snapshot", "resolution": 0 }),
        json!({ "command": "snapshot", "resolution": 9 }),
    ] {
        let (status, ..) = app.call(post(body.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    // só o comando válido chegou à plataforma
    assert_eq!(app.state.provider.commands.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn intervalo_de_posicao_valida_limites() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;
    let post =
        |body: Value| json_request("POST", "/api/v1/devices/111/commands", Some(&token), body);

    for (on, off) in [(30, 3600), (0, 0), (3, 10_800)] {
        let body = json!({ "command": "report_interval", "acc_on_secs": on, "acc_off_secs": off });
        let (status, ..) = app.call(post(body)).await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }
    assert_eq!(
        app.state.provider.commands.lock().unwrap()[0].1,
        Command::ReportInterval {
            acc_on_secs: 30,
            acc_off_secs: 3600
        }
    );

    for body in [
        json!({ "command": "report_interval", "acc_on_secs": 2, "acc_off_secs": 60 }),
        json!({ "command": "report_interval", "acc_on_secs": 30, "acc_off_secs": 10_801 }),
        json!({ "command": "report_interval", "acc_on_secs": 30 }),
        json!({ "command": "report_interval", "acc_on_secs": -1, "acc_off_secs": 60 }),
    ] {
        let (status, ..) = app.call(post(body.clone())).await;
        assert!(status.is_client_error(), "{body}");
    }
    // só os três válidos chegaram à plataforma
    assert_eq!(app.state.provider.commands.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn comando_desconhecido_e_recusado() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    let (status, ..) = app
        .call(json_request(
            "POST",
            "/api/v1/devices/111/commands",
            Some(&token),
            json!({ "command": "formatar_disco" }),
        ))
        .await;
    assert!(status.is_client_error(), "{status}");
    assert!(app.state.provider.commands.lock().unwrap().is_empty());
}

// ---- Vídeo ----

#[tokio::test]
async fn video_entrega_token_temporario() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    let (status, _, body) = app
        .call(get("/api/v1/devices/111/video", Some(&token)))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["token"], "t0k3n");
    assert_eq!(body["expires_in_secs"], 300);
    assert_eq!(body["device_id"], "111");
    assert_eq!(body["max_session_secs"], 300);
    assert_eq!(body["codetype"], 1);
}

#[tokio::test]
async fn video_tem_cota_de_sessoes_por_usuario() {
    let mut app = app().await;
    app.state = app
        .state
        .clone()
        .with_video_limits(2, std::time::Duration::from_secs(120));
    app.router = router(app.state.clone());
    app.user("rafa", &["111"]).await;
    app.user("bia", &["111"]).await;
    let rafa = app.login("rafa").await;
    let bia = app.login("bia").await;

    for _ in 0..2 {
        let (status, _, body) = app
            .call(get("/api/v1/devices/111/video", Some(&rafa)))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["max_session_secs"], 120);
    }
    let (status, headers, body) = app
        .call(get("/api/v1/devices/111/video", Some(&rafa)))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(headers.contains_key(header::RETRY_AFTER));
    assert_eq!(body["error"]["code"], "quota_exceeded");

    // A cota é de cada usuário.
    let (status, _, _) = app.call(get("/api/v1/devices/111/video", Some(&bia))).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn video_sem_acesso_nao_gasta_cota() {
    let mut app = app().await;
    app.state = app
        .state
        .clone()
        .with_video_limits(1, std::time::Duration::from_secs(300));
    app.router = router(app.state.clone());
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    let (status, _, _) = app
        .call(get("/api/v1/devices/222/video", Some(&token)))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = app
        .call(get("/api/v1/devices/111/video", Some(&token)))
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn video_com_cota_zero_nao_limita() {
    let mut app = app().await;
    app.state = app
        .state
        .clone()
        .with_video_limits(0, std::time::Duration::from_secs(300));
    app.router = router(app.state.clone());
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    for _ in 0..20 {
        let (status, _, _) = app
            .call(get("/api/v1/devices/111/video", Some(&token)))
            .await;
        assert_eq!(status, StatusCode::OK);
    }
}

// ---- Erros da plataforma ----

#[tokio::test]
async fn limite_da_plataforma_vira_503_com_retry_after() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;
    app.state.provider.failure.store(1, Ordering::SeqCst);

    let (status, headers, body) = app.call(get("/api/v1/devices/111", Some(&token))).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(headers.contains_key(header::RETRY_AFTER));
    assert_eq!(body["error"]["code"], "rate_limited");
}

#[tokio::test]
async fn erro_de_chave_nao_vaza_detalhes_ao_cliente() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;
    app.state.provider.failure.store(2, Ordering::SeqCst);

    let (status, _, body) = app.call(get("/api/v1/devices/111", Some(&token))).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(!body.to_string().contains("segredo-interno"), "{body}");
}

// ---- Alertas ----

const NOW: &str = "2026-12-12T12:00:00Z";

#[tokio::test]
async fn alertas_de_uma_camera_traduzem_o_alarme_para_json() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    let (status, _, body) = app
        .call(get(
            &format!("/api/v1/devices/111/alarms?to={NOW}"),
            Some(&token),
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["page"], 1);
    assert_eq!(body["page_size"], 50);
    assert_eq!(body["total"], 1);
    let a = &body["items"][0];
    assert_eq!(a["device_id"], "111");
    assert_eq!(a["source"], "ai");
    assert_eq!(a["kind"], "Road Departure");
    assert_eq!(a["kind_id"], 207);
    assert_eq!(a["time"], "2026-12-12T12:00:00+00:00");
    assert_eq!(a["coordinates"]["latitude"], -23.55);
}

#[tokio::test]
async fn alertas_usam_24h_e_pagina_padrao_sem_filtros() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    let (status, ..) = app
        .call(get("/api/v1/devices/111/alarms", Some(&token)))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, q) = app.state.provider.alarm_requests.lock().unwrap()[0].clone();
    assert_eq!((q.to - q.from).num_hours(), 24);
    assert_eq!((q.page, q.page_size, q.source), (1, 50, None));
}

#[tokio::test]
async fn alertas_repassam_intervalo_origem_e_paginacao() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    let uri = "/api/v1/devices/111/alarms?from=2026-12-10T00:00:00-03:00&to=2026-12-11T00:00:00Z\
               &source=general&page=3&page_size=20";
    let (status, ..) = app.call(get(uri, Some(&token))).await;
    assert_eq!(status, StatusCode::OK);
    let (devices, q) = app.state.provider.alarm_requests.lock().unwrap()[0].clone();
    assert_eq!(devices, ["111"]);
    assert_eq!(q.from.to_rfc3339(), "2026-12-10T03:00:00+00:00");
    assert_eq!(q.to.to_rfc3339(), "2026-12-11T00:00:00+00:00");
    assert_eq!(q.source, Some(AlarmSource::General));
    assert_eq!((q.page, q.page_size), (3, 20));
}

#[tokio::test]
async fn alertas_recusam_parametros_invalidos_sem_chamar_a_plataforma() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    for query in [
        "from=ontem",
        "to=2026-12-12",
        "from=2026-12-12T00:00:00Z&to=2026-12-11T00:00:00Z", // invertido
        "from=2026-12-12T00:00:00Z&to=2026-12-12T00:00:00Z", // vazio
        "from=2026-10-01T00:00:00Z&to=2026-12-01T00:00:00Z", // mais de 31 dias
        "source=tudo",
        "page=0",
        "page=abc",
        "page=10001",
        "page_size=0",
        "page_size=101",
        "page_size=-1",
    ] {
        let (status, _, body) = app
            .call(get(
                &format!("/api/v1/devices/111/alarms?{query}"),
                Some(&token),
            ))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(body["error"]["code"], "bad_request", "{query}");
    }
    assert!(app.state.provider.alarm_requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn alertas_de_camera_sem_acesso_respondem_404() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    app.user("ana", &["333"]).await;
    let token = app.login("rafa").await;

    for uri in [
        "/api/v1/devices/333/alarms",
        "/api/v1/devices/999/alarms",
        "/api/v1/devices/1%2C333/alarms", // tentativa de juntar câmeras
    ] {
        let (status, ..) = app.call(get(uri, Some(&token))).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    assert!(app.state.provider.alarm_requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn alertas_exigem_token() {
    let app = app().await;
    for uri in ["/api/v1/devices/111/alarms", "/api/v1/alarms"] {
        let (status, ..) = app.call(get(uri, None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

#[tokio::test]
async fn alertas_de_todas_as_cameras_so_consultam_as_do_usuario() {
    let app = app().await;
    app.user("rafa", &["111", "222"]).await;
    app.user("ana", &["333"]).await;
    let token = app.login("rafa").await;

    let (status, _, body) = app.call(get("/api/v1/alarms", Some(&token))).await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["device_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["111", "222"]);
    assert_eq!(
        app.state.provider.alarm_requests.lock().unwrap()[0].0,
        ["111", "222"]
    );
}

#[tokio::test]
async fn usuario_sem_cameras_recebe_alertas_vazios_sem_chamar_a_plataforma() {
    let app = app().await;
    app.user("rafa", &[]).await;
    let token = app.login("rafa").await;

    let (status, _, body) = app.call(get("/api/v1/alarms", Some(&token))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"], json!([]));
    assert_eq!(body["total"], 0);
    assert!(app.state.provider.alarm_requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn limite_local_dos_alertas_vira_503_com_retry_after() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;
    app.state.provider.failure.store(3, Ordering::SeqCst);

    for uri in ["/api/v1/devices/111/alarms", "/api/v1/alarms"] {
        let (status, headers, body) = app.call(get(uri, Some(&token))).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{uri}");
        assert_eq!(body["error"]["code"], "rate_limited");
        // 42 s de espera viram 43 no cabeçalho: arredonda para cima
        assert_eq!(headers[header::RETRY_AFTER], "43", "{uri}");
    }
}

#[tokio::test]
async fn limite_da_plataforma_nos_alertas_vira_503_com_retry_after() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;
    app.state.provider.failure.store(1, Ordering::SeqCst);

    let (status, headers, _) = app
        .call(get("/api/v1/devices/111/alarms", Some(&token)))
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(headers.contains_key(header::RETRY_AFTER));
}

// ---- Cota de alertas por usuário ----

fn quota(max_requests: u32) -> QuotaConfig {
    QuotaConfig {
        max_requests,
        window: Duration::from_secs(60),
    }
}

#[tokio::test]
async fn cota_por_usuario_responde_429_sem_afetar_os_outros() {
    let app = app_with_quota(quota(2)).await;
    app.user("rafa", &["111"]).await;
    app.user("ana", &["333"]).await;
    let rafa = app.login("rafa").await;
    let ana = app.login("ana").await;

    for uri in ["/api/v1/devices/111/alarms", "/api/v1/alarms"] {
        let (status, ..) = app.call(get(uri, Some(&rafa))).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
    }
    // a cota vale para as duas rotas juntas
    for uri in ["/api/v1/devices/111/alarms", "/api/v1/alarms"] {
        let (status, headers, body) = app.call(get(uri, Some(&rafa))).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{uri}");
        assert_eq!(body["error"]["code"], "quota_exceeded");
        let secs: u64 = headers[header::RETRY_AFTER]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!((1..=61).contains(&secs), "{secs}");
    }
    // a plataforma só viu os dois primeiros pedidos
    assert_eq!(app.state.provider.alarm_requests.lock().unwrap().len(), 2);

    // outro usuário não é afetado
    let (status, ..) = app.call(get("/api/v1/alarms", Some(&ana))).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn pedidos_recusados_ou_sem_camera_nao_gastam_a_cota() {
    let app = app_with_quota(quota(1)).await;
    app.user("rafa", &["111"]).await;
    app.user("vazio", &[]).await;
    let rafa = app.login("rafa").await;
    let vazio = app.login("vazio").await;

    for _ in 0..3 {
        // 404 (sem acesso), 400 (parâmetro inválido) e usuário sem câmeras
        let (status, ..) = app
            .call(get("/api/v1/devices/999/alarms", Some(&rafa)))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, ..) = app
            .call(get("/api/v1/devices/111/alarms?page=0", Some(&rafa)))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, ..) = app.call(get("/api/v1/alarms", Some(&vazio))).await;
        assert_eq!(status, StatusCode::OK);
    }
    // a única vaga do Rafa continua inteira
    let (status, ..) = app
        .call(get("/api/v1/devices/111/alarms", Some(&rafa)))
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn cota_zero_desliga_o_limite() {
    let app = app_with_quota(quota(0)).await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;
    for _ in 0..10 {
        let (status, ..) = app
            .call(get("/api/v1/devices/111/alarms", Some(&token)))
            .await;
        assert_eq!(status, StatusCode::OK);
    }
}

#[tokio::test]
async fn cota_nao_vale_para_as_outras_rotas() {
    let app = app_with_quota(quota(1)).await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;
    app.call(get("/api/v1/devices/111/alarms", Some(&token)))
        .await;
    for _ in 0..3 {
        let (status, ..) = app.call(get("/api/v1/devices/111", Some(&token))).await;
        assert_eq!(status, StatusCode::OK);
    }
}

// ---- Login ----

const ES_PRIVATE: &str = include_str!("fixtures/test-only-es256-a-private.pem");
const ES_PUBLIC: &str = include_str!("fixtures/test-only-es256-a-public.pem");

fn hs_config() -> AuthConfig {
    AuthConfig {
        algorithm: Algorithm::HS256,
        key: SECRET.into(),
        issuer: None,
        audience: None,
        previous_key: None,
        not_before: None,
    }
}

async fn app_with_login(config: AuthConfig, signing_key: Option<&str>) -> App {
    let access = Arc::new(FakeAccess::default());
    let verifier = TokenVerifier::new(&config).unwrap();
    let issuer = TokenIssuer::new(&config, signing_key, Duration::from_secs(900)).unwrap();
    let state = AppState::new(
        Arc::new(FakeProvider::default()),
        verifier,
        SharedAccess(Arc::clone(&access)),
    )
    .with_login(LoginService::new(FakeAuthenticator, issuer));
    App {
        router: router(state.clone()),
        state,
        access,
    }
}

fn login_request(user: &str, pass: &str) -> Request<Body> {
    json_request(
        "POST",
        "/api/v1/auth/login",
        None,
        json!({ "username": user, "password": pass }),
    )
}

#[tokio::test]
async fn login_desligado_responde_404_mesmo_com_corpo_estranho() {
    let app = app().await; // sem LoginService, como com AUTH_LOGIN_ENABLED=false
    for body in [
        json!({ "username": "ana", "password": "s3nha!" }),
        json!({}),
    ] {
        let (status, ..) = app
            .call(json_request("POST", "/api/v1/auth/login", None, body))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn login_certo_emite_token_que_o_proprio_servidor_aceita() {
    let app = app_with_login(hs_config(), None).await;
    app.user("rafa", &["111"]).await;

    let (status, headers, body) = app.call(login_request("ana", "s3nha!")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["token_type"], "Bearer");
    assert_eq!(body["expires_in_secs"], 900);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");

    let token = body["token"].as_str().unwrap();
    let (status, _, devices) = app.call(get("/api/v1/devices", Some(token))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(devices[0]["device_id"], "111");
}

#[tokio::test]
async fn token_emitido_traz_sub_e_expiracao_curta() {
    let app = app_with_login(hs_config(), None).await;
    let (_, _, body) = app.call(login_request("ana", "s3nha!")).await;
    let token = body["token"].as_str().unwrap();

    let mut v = jsonwebtoken::Validation::new(Algorithm::HS256);
    v.validate_aud = false;
    let claims = jsonwebtoken::decode::<Value>(
        token,
        &jsonwebtoken::DecodingKey::from_secret(SECRET.as_bytes()).unwrap(),
        &v,
    )
    .unwrap()
    .claims;
    assert_eq!(claims["sub"], "rafa");
    assert_eq!(
        claims["exp"].as_i64().unwrap() - claims["iat"].as_i64().unwrap(),
        900
    );
}

#[tokio::test]
async fn login_com_chave_assimetrica_e_issuer_e_audience() {
    let config = AuthConfig {
        algorithm: Algorithm::ES256,
        key: ES_PUBLIC.into(),
        issuer: Some("eh80".into()),
        audience: Some("app".into()),
        previous_key: None,
        not_before: None,
    };
    let app = app_with_login(config, Some(ES_PRIVATE)).await;
    app.user("rafa", &["111"]).await;

    let (_, _, body) = app.call(login_request("ana", "s3nha!")).await;
    let token = body["token"].as_str().unwrap();
    let (status, ..) = app.call(get("/api/v1/devices", Some(token))).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn emissor_assimetrico_exige_chave_privada() {
    let config = AuthConfig {
        algorithm: Algorithm::ES256,
        key: ES_PUBLIC.into(),
        issuer: None,
        audience: None,
        previous_key: None,
        not_before: None,
    };
    assert!(TokenIssuer::new(&config, None, Duration::from_secs(60)).is_err());
    assert!(TokenIssuer::new(&config, Some("lixo"), Duration::from_secs(60)).is_err());
}

#[tokio::test]
async fn credenciais_erradas_dao_a_mesma_resposta_generica() {
    let app = app_with_login(hs_config(), None).await;
    let mut bodies = Vec::new();
    for (user, pass) in [("ana", "errada"), ("fulano", "s3nha!"), ("fulano", "x")] {
        let (status, _, body) = app.call(login_request(user, pass)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "invalid_credentials");
        assert!(!body.to_string().contains(pass), "{body}");
        bodies.push(body);
    }
    // não dá para distinguir usuário inexistente de senha errada
    assert!(bodies.windows(2).all(|w| w[0] == w[1]));
}

#[tokio::test]
async fn falha_da_fonte_vira_502_sem_vazar_detalhes() {
    let app = app_with_login(hs_config(), None).await;
    let (status, _, body) = app.call(login_request("ana", "queda")).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(!body.to_string().contains("segredo-interno"), "{body}");
    assert!(!body.to_string().contains("queda"), "{body}");
}

#[tokio::test]
async fn login_valida_o_corpo() {
    let app = app_with_login(hs_config(), None).await;
    let longo = "a".repeat(300);
    for body in [
        json!({ "username": "", "password": "x" }),
        json!({ "username": "  ", "password": "x" }),
        json!({ "username": "ana", "password": "" }),
        json!({ "username": "a\u{0}b", "password": "x" }),
        json!({ "username": longo, "password": "x" }),
        json!({ "username": "ana", "password": longo }),
        json!({ "username": "ana" }),
        json!({ "username": 1, "password": 2 }),
    ] {
        let (status, _, resp) = app
            .call(json_request(
                "POST",
                "/api/v1/auth/login",
                None,
                body.clone(),
            ))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(resp["error"]["code"], "bad_request");
    }
}

#[tokio::test]
async fn login_limita_tentativas_por_usuario() {
    let app = app_with_login(hs_config(), None).await;
    for _ in 0..5 {
        let (status, ..) = app.call(login_request("ana", "errada")).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // a sexta é barrada, mesmo com a senha certa e com outra caixa no nome
    for user in ["ana", "ANA"] {
        let (status, headers, body) = app.call(login_request(user, "s3nha!")).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{user}");
        assert_eq!(body["error"]["code"], "quota_exceeded");
        assert!(headers.contains_key(header::RETRY_AFTER));
    }
    // outro usuário não é afetado
    let (status, ..) = app.call(login_request("fulano", "x")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

// ---- Alertas ativos ----

#[tokio::test]
async fn active_pede_so_alarmes_ativos_sem_intervalo() {
    let app = app_with_quota(quota(0)).await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    for uri in [
        "/api/v1/devices/111/alarms?active=true",
        "/api/v1/devices/111/alarms?active=true&source=general",
        "/api/v1/alarms?active=true",
    ] {
        let (status, ..) = app.call(get(uri, Some(&token))).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
    }
    let requests = app.state.provider.alarm_requests.lock().unwrap().clone();
    assert!(requests.iter().all(|(_, q)| q.active));
    assert_eq!(requests[1].1.source, Some(AlarmSource::General));
    // sem active, o padrão continua sendo a consulta por intervalo
    drop(requests);
    app.call(get("/api/v1/devices/111/alarms?active=false", Some(&token)))
        .await;
    assert!(
        !app.state.provider.alarm_requests.lock().unwrap()[3]
            .1
            .active
    );
}

#[tokio::test]
async fn active_recusa_combinacoes_sem_sentido() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    for query in [
        "active=true&from=2026-12-11T00:00:00Z",
        "active=true&to=2026-12-12T00:00:00Z",
        "active=true&source=ai",
        "active=talvez",
        "active=1",
    ] {
        let (status, _, body) = app
            .call(get(
                &format!("/api/v1/devices/111/alarms?{query}"),
                Some(&token),
            ))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(body["error"]["code"], "bad_request");
    }
    assert!(app.state.provider.alarm_requests.lock().unwrap().is_empty());
}

// ---- Renovação do token ----

fn refresh_request(refresh_token: &str) -> Request<Body> {
    json_request(
        "POST",
        "/api/v1/auth/refresh",
        None,
        json!({ "refresh_token": refresh_token }),
    )
}

/// Faz login e devolve (token de acesso, token de renovação).
async fn login_tokens(app: &App, user: &str) -> (String, String) {
    let (status, _, body) = app.call(login_request(user, "s3nha!")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    (
        body["token"].as_str().unwrap().to_owned(),
        body["refresh_token"].as_str().unwrap().to_owned(),
    )
}

#[tokio::test]
async fn login_entrega_token_de_renovacao() {
    let app = app_with_login(hs_config(), None).await;
    let (_, _, body) = app.call(login_request("ana", "s3nha!")).await;
    assert!(body["refresh_token"].is_string(), "{body}");
    assert_eq!(body["refresh_expires_in_secs"], 7 * 86_400);
}

#[tokio::test]
async fn renovacao_entrega_novo_token_de_acesso() {
    let app = app_with_login(hs_config(), None).await;
    app.user("rafa", &["111"]).await;
    let (_, refresh) = login_tokens(&app, "ana").await;

    let (status, headers, body) = app.call(refresh_request(&refresh)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(body["expires_in_secs"], 900);
    // o token de renovação não muda: ele expira na data fixada no login
    assert!(body.get("refresh_token").is_none(), "{body}");

    let token = body["token"].as_str().unwrap();
    let (status, ..) = app.call(get("/api/v1/devices", Some(token))).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn token_de_renovacao_nao_serve_como_acesso_e_vice_versa() {
    let app = app_with_login(hs_config(), None).await;
    app.user("rafa", &["111"]).await;
    let (access, refresh) = login_tokens(&app, "ana").await;

    let (status, ..) = app.call(get("/api/v1/devices", Some(&refresh))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // nem o token de acesso, nem um token externo servem para renovar
    for token in [access, mint(SECRET, "rafa", 3600)] {
        let (status, _, body) = app.call(refresh_request(&token)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "unauthorized");
    }
}

#[tokio::test]
async fn renovacao_recusa_usuario_desativado_na_fonte() {
    let app = app_with_login(hs_config(), None).await;
    let (_, refresh) = login_tokens(&app, "bia").await;
    let (status, _, body) = app.call(refresh_request(&refresh)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "unauthorized");
}

#[tokio::test]
async fn falha_da_fonte_na_renovacao_vira_502() {
    let app = app_with_login(hs_config(), None).await;
    let (_, refresh) = login_tokens(&app, "cai").await;
    let (status, _, body) = app.call(refresh_request(&refresh)).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(!body.to_string().contains("segredo-interno"), "{body}");
}

#[tokio::test]
async fn renovacao_valida_o_corpo_e_o_token() {
    let app = app_with_login(hs_config(), None).await;
    for body in [json!({}), json!({ "refresh_token": 1 })] {
        let (status, ..) = app
            .call(json_request("POST", "/api/v1/auth/refresh", None, body))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    for token in ["", "lixo", &"a".repeat(5000)] {
        let (status, ..) = app.call(refresh_request(token)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn renovacao_limita_pedidos_por_usuario() {
    let app = app_with_login(hs_config(), None).await;
    let (_, refresh) = login_tokens(&app, "ana").await;
    for _ in 0..10 {
        let (status, ..) = app.call(refresh_request(&refresh)).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, headers, body) = app.call(refresh_request(&refresh)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["error"]["code"], "quota_exceeded");
    assert!(headers.contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn renovacao_desligada_responde_404() {
    let app = app().await;
    let (status, ..) = app.call(refresh_request("qualquer")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn corte_global_derruba_tokens_de_acesso_e_de_renovacao() {
    // Tokens emitidos antes do corte.
    let app = app_with_login(hs_config(), None).await;
    app.user("rafa", &["111"]).await;
    let (access, refresh) = login_tokens(&app, "ana").await;

    // O servidor reinicia com AUTH_TOKENS_NOT_BEFORE depois da emissão.
    let config = AuthConfig {
        not_before: Some(chrono::Utc::now().timestamp() + 1),
        ..hs_config()
    };
    let app = app_with_login(config, None).await;
    app.user("rafa", &["111"]).await;
    let (status, ..) = app.call(get("/api/v1/devices", Some(&access))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, ..) = app.call(refresh_request(&refresh)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

// ---- Camadas HTTP: cabeçalhos, limite de corpo e CORS ----

#[tokio::test]
async fn respostas_levam_cabecalhos_de_seguranca() {
    let app = app().await;
    for req in [get("/health", None), get("/api/v1/devices", None)] {
        let (_, headers, _) = app.call(req).await;
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY");
        assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert!(
            headers[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .contains("default-src 'none'")
        );
    }
}

#[tokio::test]
async fn corpo_grande_demais_responde_413_no_formato_da_api() {
    let app = app_with_login(hs_config(), None).await;
    let big = "a".repeat(eh80_camera::server::MAX_BODY_BYTES);
    let (status, _, body) = app.call(login_request("ana", &big)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"]["code"], "payload_too_large");
}

async fn app_with_cors(origins: &[&str]) -> App {
    let access = Arc::new(FakeAccess::default());
    let state = AppState::new(
        Arc::new(FakeProvider::default()),
        verifier(),
        SharedAccess(Arc::clone(&access)),
    )
    .with_cors(origins.iter().map(|o| (*o).to_owned()).collect());
    App {
        router: router(state.clone()),
        state,
        access,
    }
}

fn preflight(origin: &str) -> Request<Body> {
    Request::builder()
        .method("OPTIONS")
        .uri("/api/v1/devices")
        .header(header::ORIGIN, origin)
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
        .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "authorization")
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn cors_aceita_so_as_origens_configuradas() {
    let app = app_with_cors(&["https://app.exemplo.com"]).await;

    let (status, headers, _) = app.call(preflight("https://app.exemplo.com")).await;
    assert!(status.is_success(), "{status}");
    assert_eq!(
        headers[header::ACCESS_CONTROL_ALLOW_ORIGIN],
        "https://app.exemplo.com"
    );
    assert!(
        headers[header::ACCESS_CONTROL_ALLOW_HEADERS]
            .to_str()
            .unwrap()
            .contains("authorization")
    );
    assert!(!headers.contains_key(header::ACCESS_CONTROL_ALLOW_CREDENTIALS));

    // resposta de erro também leva o cabeçalho, para o app web ler o erro
    let req = Request::builder()
        .uri("/api/v1/devices")
        .header(header::ORIGIN, "https://app.exemplo.com")
        .body(Body::empty())
        .unwrap();
    let (status, headers, _) = app.call(req).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        headers[header::ACCESS_CONTROL_ALLOW_ORIGIN],
        "https://app.exemplo.com"
    );

    let (_, headers, _) = app.call(preflight("https://malicioso.exemplo")).await;
    assert!(!headers.contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN));
}

#[tokio::test]
async fn sem_origens_configuradas_nao_ha_cors() {
    let app = app().await;
    let (_, headers, _) = app.call(preflight("https://app.exemplo.com")).await;
    assert!(!headers.contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN));
}

#[test]
fn origens_do_cors_sao_validadas() {
    use eh80_camera::server::config::parse_cors_origins;
    assert_eq!(
        parse_cors_origins(" https://app.exemplo.com , http://localhost:5173 ").unwrap(),
        ["https://app.exemplo.com", "http://localhost:5173"]
    );
    for bad in [
        "*",
        "app.exemplo.com",
        "https://app.exemplo.com/",
        "https://app.exemplo.com/caminho",
        "https://App.Exemplo.com",
        "ftp://app.exemplo.com",
        "https://",
    ] {
        assert!(parse_cors_origins(bad).is_err(), "{bad}");
    }
}

#[test]
fn login_vem_ligado_por_padrao() {
    use eh80_camera::server::config::parse_login_enabled;
    for (raw, enabled) in [
        (None, true),
        (Some("true"), true),
        (Some("1"), true),
        (Some(" false "), false),
        (Some("0"), false),
    ] {
        assert_eq!(parse_login_enabled(raw).unwrap(), enabled, "{raw:?}");
    }
    for bad in ["sim", "TRUE", "yes"] {
        assert!(parse_login_enabled(Some(bad)).is_err(), "{bad}");
    }
}
