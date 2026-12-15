//! Login: confere usuário e senha na plataforma (`POST /user/getUserKey`).
//!
//! A plataforma devolve também a chave de API do usuário. Este módulo **nunca
//! a lê**: o tipo de resposta só tem o ID do usuário, então a chave não chega
//! a ser guardada, registrada nem repassada.
//!
//! Na prática a plataforma exige o cabeçalho `key` nesta chamada, ao
//! contrário do que a documentação mostra: sem ele, `504 Access code missing`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::BsjClient;
use crate::server::access::BoxFuture;
use crate::server::login::Authenticator;
use crate::{Error, Result};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserKeyReply {
    user_id: i64,
}

impl BsjClient {
    /// Confere as credenciais e devolve o ID do usuário na plataforma.
    ///
    /// Credenciais erradas voltam como [`Error::BadRequest`] (código 400).
    pub async fn verify_user(&self, user_name: &str, password: &str) -> Result<i64> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            user_name: &'a str,
            password: &'a str,
        }
        let reply: UserKeyReply = self
            .post(
                "/user/getUserKey",
                &Body {
                    user_name,
                    password,
                },
            )
            .await?;
        Ok(reply.user_id)
    }
}

/// [`Authenticator`] sobre a plataforma BSJ.
pub struct BsjAuthenticator {
    client: Arc<BsjClient>,
}

impl BsjAuthenticator {
    pub fn new(client: Arc<BsjClient>) -> Self {
        Self { client }
    }
}

impl Authenticator for BsjAuthenticator {
    fn authenticate<'a>(
        &'a self,
        user_name: &'a str,
        password: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(async move {
            match self.client.verify_user(user_name, password).await {
                Ok(id) => Ok(Some(id.to_string())),
                // 400 é "usuário ou senha incorretos" (confirmado na plataforma real).
                Err(Error::BadRequest(_)) => Ok(None),
                Err(e) => Err(e),
            }
        })
    }

    /// Confere com `getChildVehicle`, a mesma chamada das permissões, mas sem
    /// cache. Usuário fora da árvore da conta (401) ou sem dados conta como
    /// inativo. **Não confirmado** na plataforma real que um usuário desativado
    /// (e não excluído) responda assim (#26).
    fn is_active<'a>(&'a self, user_id: &'a str) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move {
            // O ID na BSJ é numérico. Outra coisa não é um usuário dela.
            let Ok(id) = user_id.parse::<i64>() else {
                return Ok(false);
            };
            match self.client.child_vehicles(id).await {
                Ok(_) => Ok(true),
                Err(Error::Unauthorized(_) | Error::EmptyData) => Ok(false),
                Err(e) => Err(e),
            }
        })
    }
}
