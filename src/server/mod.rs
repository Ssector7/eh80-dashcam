//! Servidor HTTP do projeto (API pública para o app mobile e a web).
//!
//! O servidor é genérico em [`crate::domain::CameraProvider`], então não sabe
//! se os dados vêm da plataforma BSJ ou de um servidor JT808 próprio.

pub mod admin;
pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod state;

pub use config::ServerConfig;
pub use db::Db;
pub use state::AppState;
