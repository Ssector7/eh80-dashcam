//! Cliente e tipos de domínio para integrar com a câmera EH80.
//!
//! - [`domain`]: tipos próprios do projeto e o trait [`domain::CameraProvider`].
//! - [`bsj`]: implementação sobre a API da plataforma BSJ (fase 1).
//!
//! O resto do sistema deve depender só de [`domain`], para que a plataforma
//! possa ser trocada por um servidor JT808/JT1078 próprio (fase 2).

pub mod bsj;
pub mod domain;
pub mod error;
pub mod server;

pub use error::{Error, Result};
