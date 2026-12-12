//! Funções auxiliares de desserialização.
//!
//! A documentação da plataforma mistura número e texto no mesmo campo
//! (por exemplo, `terminalNo`). Estas funções aceitam os dois.

use serde::{Deserialize, Deserializer};
use serde_json::Value;

pub(super) fn opt_string_or_number<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<String>, D::Error> {
    match Option::<Value>::deserialize(d)? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(Value::Number(n)) => Ok(Some(n.to_string())),
        Some(other) => Err(serde::de::Error::custom(format!(
            "esperava texto ou número, veio {other}"
        ))),
    }
}

pub(super) fn string_or_number<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    opt_string_or_number(d)?
        .ok_or_else(|| serde::de::Error::custom("esperava texto ou número, veio nulo"))
}
