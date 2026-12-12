use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use eh80_camera::domain::{
    CameraProvider, Command, CommandId, CommandStatus, Coordinates, DeviceId, DeviceSnapshot,
    DeviceStatus, PositionFix, VideoAccess,
};
use eh80_camera::server::auth::Jwt;
use eh80_camera::server::{AppState, Db, admin, router};
use eh80_camera::{Error, Result};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const PASSWORD: &str = "uma-senha-bem-longa";
const SECRET: &str = "segredo-de-teste-com-mais-de-32-caracteres";

/// Provedor falso: devolve dados fixos, registra o que foi pedido e pode falhar.
#[derive(Default)]
struct FakeProvider {
    requested: Mutex<Vec<Vec<String>>>,
    commands: Mutex<Vec<(String, Command)>>,
    /// 0 = normal, 1 = limite de requisições, 2 = chave inválida.
    failure: AtomicU8,
}

impl FakeProvider {
    fn check(&self) -> Result<()> {
        match self.failure.load(Ordering::SeqCst) {
            1 => Err(Error::RateLimited("too frequently".into())),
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
}

struct App {
    router: Router,
    state: AppState<FakeProvider>,
}

async fn app() -> App {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let jwt = Jwt::new(SECRET, Duration::from_secs(3600)).unwrap();
    let state = AppState::new(FakeProvider::default(), db, jwt).unwrap();
    App {
        router: router(state.clone()),
        state,
    }
}

impl App {
    async fn call(&self, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Value) {
        let resp = self.router.clone().oneshot(req).await.unwrap();
        let (parts, body) = resp.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (parts.status, parts.headers, json)
    }

    async fn user(&self, name: &str, devices: &[&str]) {
        admin::create_user(&self.state.db, name, PASSWORD)
            .await
            .unwrap();
        for d in devices {
            admin::grant_device(&self.state.db, name, d).await.unwrap();
        }
    }

    async fn login(&self, name: &str) -> String {
        let (status, _, body) = self
            .call(json_request(
                "POST",
                "/api/v1/auth/login",
                None,
                json!({
                    "username": name, "password": PASSWORD
                }),
            ))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["token"].as_str().unwrap().to_owned()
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

// ---- Saúde e login ----

#[tokio::test]
async fn health_nao_exige_login() {
    let app = app().await;
    let (status, _, body) = app.call(get("/health", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn login_certo_devolve_token_valido() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    let token = app.login("rafa").await;

    let (status, ..) = app.call(get("/api/v1/devices", Some(&token))).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn login_errado_nao_revela_se_o_usuario_existe() {
    let app = app().await;
    app.user("rafa", &[]).await;

    let senha_errada = json_request(
        "POST",
        "/api/v1/auth/login",
        None,
        json!({ "username": "rafa", "password": "senha-errada-123" }),
    );
    let usuario_inexistente = json_request(
        "POST",
        "/api/v1/auth/login",
        None,
        json!({ "username": "ninguem", "password": PASSWORD }),
    );

    let (s1, _, b1) = app.call(senha_errada).await;
    let (s2, _, b2) = app.call(usuario_inexistente).await;
    assert_eq!(s1, StatusCode::UNAUTHORIZED);
    assert_eq!(s2, StatusCode::UNAUTHORIZED);
    assert_eq!(b1, b2, "a resposta deve ser idêntica");
}

#[tokio::test]
async fn usuario_e_insensivel_a_maiusculas() {
    let app = app().await;
    app.user("Rafa", &[]).await;
    let (status, ..) = app
        .call(json_request(
            "POST",
            "/api/v1/auth/login",
            None,
            json!({ "username": "rafa", "password": PASSWORD }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
}

// ---- Autenticação das rotas ----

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
    let outro = Jwt::new(
        "outro-segredo-diferente-com-32-caracteres!",
        Duration::from_secs(60),
    )
    .unwrap()
    .issue(1)
    .unwrap();
    let (status, ..) = app.call(get("/api/v1/devices", Some(&outro))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn token_expirado_e_recusado() {
    let app = app().await;
    // Token assinado com o segredo certo, mas vencido há uma hora.
    let token = {
        use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
        let now = chrono::Utc::now().timestamp();
        encode(
            &Header::new(Algorithm::HS256),
            &json!({ "sub": "1", "iat": now - 4000, "exp": now - 3600 }),
            &EncodingKey::from_secret(SECRET.as_bytes()).unwrap(),
        )
        .unwrap()
    };
    let (status, ..) = app.call(get("/api/v1/devices", Some(&token))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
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
async fn envia_comando_e_o_dono_consulta_o_resultado() {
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
        .call(get(&format!("/api/v1/commands/{id}"), Some(&token)))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "succeeded");
}

#[tokio::test]
async fn so_quem_enviou_consulta_o_resultado() {
    let app = app().await;
    app.user("rafa", &["111"]).await;
    app.user("ana", &["111"]).await; // mesma câmera, outro usuário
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

    let (status, ..) = app
        .call(get(&format!("/api/v1/commands/{id}"), Some(&ana)))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, ..) = app
        .call(get("/api/v1/commands/desconhecido", Some(&rafa)))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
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

// ---- Administração ----

#[tokio::test]
async fn admin_recusa_senha_fraca_usuario_repetido_e_id_com_virgula() {
    let app = app().await;
    let db = &app.state.db;

    assert!(admin::create_user(db, "rafa", "curta").await.is_err());
    assert!(admin::create_user(db, "r", PASSWORD).await.is_err());
    admin::create_user(db, "rafa", PASSWORD).await.unwrap();
    assert!(admin::create_user(db, "RAFA", PASSWORD).await.is_err());

    for ruim in ["1,2", "", "abc def", "1;2", &"9".repeat(33)] {
        assert!(
            admin::grant_device(db, "rafa", ruim).await.is_err(),
            "{ruim:?}"
        );
    }
    assert!(admin::grant_device(db, "ninguem", "111").await.is_err());
    admin::grant_device(db, "rafa", "111").await.unwrap();
    admin::grant_device(db, "rafa", "111").await.unwrap(); // repetir é inofensivo
}

#[test]
fn hash_de_senha_e_argon2_com_sal() {
    use eh80_camera::server::auth::{hash_password, verify_password};
    let a = hash_password(PASSWORD).unwrap();
    let b = hash_password(PASSWORD).unwrap();
    assert!(a.starts_with("$argon2id$"));
    assert_ne!(a, b, "o sal deve ser aleatório");
    assert!(verify_password(PASSWORD, &a));
    assert!(!verify_password("outra", &a));
    assert!(!verify_password(PASSWORD, "isto-nao-e-um-hash"));
}
