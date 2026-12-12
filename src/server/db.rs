//! Banco de dados do servidor (SQLite).
//!
//! Guarda só quem enviou cada comando, para que apenas essa pessoa consulte o
//! resultado. Usuários e permissões de câmera ficam na aplicação original.
//!
//! Versões antigas deste servidor criavam as tabelas `users`, `user_devices` e
//! `commands`. Elas não são mais usadas e não são apagadas; para limpar, apague
//! o arquivo do banco.

use std::str::FromStr;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

use crate::Result;

const SCHEMA: &[&str] = &["CREATE TABLE IF NOT EXISTS command_owners (
        command_id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        device_id TEXT NOT NULL,
        kind TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT (datetime('now'))
    )"];

#[derive(Clone)]
pub struct Db {
    pool: SqlitePool,
}

impl Db {
    /// Abre (e cria, se preciso) o banco e aplica o esquema.
    pub async fn connect(url: &str) -> Result<Self> {
        let options = SqliteConnectOptions::from_str(url)?.create_if_missing(true);
        // Banco em memória existe só dentro de uma conexão.
        let max = if url.contains(":memory:") { 1 } else { 5 };
        let pool = SqlitePoolOptions::new()
            .max_connections(max)
            .connect_with(options)
            .await?;
        let db = Self { pool };
        db.migrate().await?;
        Ok(db)
    }

    async fn migrate(&self) -> Result<()> {
        for statement in SCHEMA {
            // SQL fixo definido neste arquivo, sem dados externos.
            sqlx::query(sqlx::AssertSqlSafe(*statement))
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }

    /// Guarda quem enviou o comando, para só ele consultar o resultado.
    pub async fn record_command(
        &self,
        command_id: &str,
        user_id: &str,
        device_id: &str,
        kind: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT OR REPLACE INTO command_owners (command_id, user_id, device_id, kind) VALUES (?, ?, ?, ?)",
        )
        .bind(command_id)
        .bind(user_id)
        .bind(device_id)
        .bind(kind)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Dono do comando, se existir: `(user_id, device_id)`.
    pub async fn command_owner(&self, command_id: &str) -> Result<Option<(String, String)>> {
        let row = sqlx::query("SELECT user_id, device_id FROM command_owners WHERE command_id = ?")
            .bind(command_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| (r.get("user_id"), r.get("device_id"))))
    }
}
