//! Operações de administração: criar usuários e dar acesso às câmeras.
//!
//! Usadas pela linha de comando do binário, sem endpoint HTTP.

use super::auth::{MIN_PASSWORD_LEN, hash_password};
use super::db::Db;
use crate::{Error, Result};

/// ID de câmera aceito: 1 a 32 caracteres ASCII alfanuméricos.
///
/// Importante porque o ID vai para a plataforma em listas separadas por
/// vírgula; um ID com vírgula consultaria outras câmeras.
pub fn is_valid_device_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_valid_username(name: &str) -> bool {
    (3..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Cria um usuário. A senha precisa ter pelo menos [`MIN_PASSWORD_LEN`] caracteres.
pub async fn create_user(db: &Db, username: &str, password: &str) -> Result<i64> {
    if !is_valid_username(username) {
        return Err(Error::Config(
            "usuário deve ter de 3 a 64 caracteres: letras, números, ponto, hífen ou sublinhado"
                .into(),
        ));
    }
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(Error::Config(format!(
            "a senha precisa ter pelo menos {MIN_PASSWORD_LEN} caracteres"
        )));
    }
    let password = password.to_owned();
    let hash = tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|e| Error::Config(format!("falha ao gerar o hash: {e}")))??;
    db.create_user(username, &hash).await
}

/// Dá a um usuário acesso a uma câmera.
pub async fn grant_device(db: &Db, username: &str, device_id: &str) -> Result<()> {
    if !is_valid_device_id(device_id) {
        return Err(Error::Config(
            "ID de câmera inválido: use de 1 a 32 letras ou números".into(),
        ));
    }
    let user = db
        .find_user(username)
        .await?
        .ok_or_else(|| Error::Config(format!("o usuário {username:?} não existe")))?;
    db.grant_device(user.id, device_id).await
}
