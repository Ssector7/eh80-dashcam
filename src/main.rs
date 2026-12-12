//! Servidor da API do EH80.
//!
//! ```text
//! eh80-camera [serve]                       sobe o servidor
//! eh80-camera create-user <usuario>         cria usuário (senha em EH80_PASSWORD ou na entrada)
//! eh80-camera grant <usuario> <id-da-camera> dá acesso a uma câmera
//! ```

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use eh80_camera::Error;
use eh80_camera::bsj::BsjClient;
use eh80_camera::server::{self, AppState, Db, ServerConfig, admin, auth::Jwt, config};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] | ["serve"] => serve().await,
        ["create-user", username] => create_user(username).await,
        ["grant", username, device_id] => grant(username, device_id).await,
        _ => {
            eprintln!(
                "uso: eh80-camera [serve] | create-user <usuario> | grant <usuario> <id-da-camera>"
            );
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> Result<(), Error> {
    let cfg = ServerConfig::from_env()?;
    let provider = BsjClient::from_env()?;
    let db = Db::connect(&cfg.database_url).await?;
    let jwt = Jwt::new(&cfg.jwt_secret, cfg.token_ttl)?;
    let state = AppState::new(provider, db, jwt)?;
    server::serve(state, cfg.bind_addr).await
}

async fn create_user(username: &str) -> Result<(), Error> {
    let db = Db::connect(&config::database_url_from_env()).await?;
    let password = match std::env::var("EH80_PASSWORD") {
        Ok(p) => p,
        Err(_) => {
            // A senha não vai na linha de comando, para não ficar no histórico do shell.
            eprint!("Senha (mínimo 12 caracteres): ");
            io::stderr().flush().ok();
            let mut line = String::new();
            io::stdin()
                .lock()
                .read_line(&mut line)
                .map_err(|e| Error::Config(format!("não foi possível ler a senha: {e}")))?;
            line.trim_end_matches(['\r', '\n']).to_owned()
        }
    };
    let id = admin::create_user(&db, username, &password).await?;
    println!("usuário {username:?} criado (id {id})");
    Ok(())
}

async fn grant(username: &str, device_id: &str) -> Result<(), Error> {
    let db = Db::connect(&config::database_url_from_env()).await?;
    admin::grant_device(&db, username, device_id).await?;
    println!("{username:?} agora tem acesso à câmera {device_id}");
    Ok(())
}
