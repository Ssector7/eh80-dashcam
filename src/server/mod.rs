//! Servidor HTTP do projeto (API pública para o app mobile e a web).

pub mod config;
pub mod db;

pub use config::ServerConfig;
pub use db::Db;
