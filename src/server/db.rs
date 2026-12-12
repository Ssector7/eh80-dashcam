//! Banco de dados do servidor (SQLite): usuários, acesso às câmeras e comandos.

use std::str::FromStr;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

use crate::{Error, Result};

const SCHEMA: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS users (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        username TEXT NOT NULL UNIQUE COLLATE NOCASE,
        password_hash TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT (datetime('now'))
    )",
    "CREATE TABLE IF NOT EXISTS user_devices (
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        device_id TEXT NOT NULL,
        PRIMARY KEY (user_id, device_id)
    )",
    "CREATE TABLE IF NOT EXISTS commands (
        command_id TEXT PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        device_id TEXT NOT NULL,
        kind TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT (datetime('now'))
    )",
];

#[derive(Debug, Clone)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub password_hash: String,
}

#[derive(Clone)]
pub struct Db {
    pool: SqlitePool,
}

impl Db {
    /// Abre (e cria, se preciso) o banco e aplica o esquema.
    pub async fn connect(url: &str) -> Result<Self> {
        let options = SqliteConnectOptions::from_str(url)?
            .create_if_missing(true)
            .foreign_keys(true);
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

    /// Cria um usuário. Falha com `Error::Config` se o nome já existir.
    pub async fn create_user(&self, username: &str, password_hash: &str) -> Result<i64> {
        let result = sqlx::query("INSERT INTO users (username, password_hash) VALUES (?, ?)")
            .bind(username)
            .bind(password_hash)
            .execute(&self.pool)
            .await;
        match result {
            Ok(r) => Ok(r.last_insert_rowid()),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                Err(Error::Config(format!("o usuário {username:?} já existe")))
            }
            Err(e) => Err(e.into()),
        }
    }

    pub async fn find_user(&self, username: &str) -> Result<Option<User>> {
        let row = sqlx::query("SELECT id, username, password_hash FROM users WHERE username = ?")
            .bind(username)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| User {
            id: r.get("id"),
            username: r.get("username"),
            password_hash: r.get("password_hash"),
        }))
    }

    /// Dá ao usuário acesso a uma câmera. Repetir é inofensivo.
    pub async fn grant_device(&self, user_id: i64, device_id: &str) -> Result<()> {
        sqlx::query("INSERT OR IGNORE INTO user_devices (user_id, device_id) VALUES (?, ?)")
            .bind(user_id)
            .bind(device_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn user_devices(&self, user_id: i64) -> Result<Vec<String>> {
        let rows =
            sqlx::query("SELECT device_id FROM user_devices WHERE user_id = ? ORDER BY device_id")
                .bind(user_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(|r| r.get("device_id")).collect())
    }

    pub async fn has_device(&self, user_id: i64, device_id: &str) -> Result<bool> {
        let row = sqlx::query("SELECT 1 FROM user_devices WHERE user_id = ? AND device_id = ?")
            .bind(user_id)
            .bind(device_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.is_some())
    }

    /// Guarda quem enviou o comando, para só ele consultar o resultado.
    pub async fn record_command(
        &self,
        command_id: &str,
        user_id: i64,
        device_id: &str,
        kind: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT OR REPLACE INTO commands (command_id, user_id, device_id, kind) VALUES (?, ?, ?, ?)",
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
    pub async fn command_owner(&self, command_id: &str) -> Result<Option<(i64, String)>> {
        let row = sqlx::query("SELECT user_id, device_id FROM commands WHERE command_id = ?")
            .bind(command_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| (r.get("user_id"), r.get("device_id"))))
    }
}
