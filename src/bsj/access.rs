//! Permissões de câmera a partir da própria plataforma BSJ.
//!
//! Na fase 1 a BSJ é a fonte de verdade de usuários e câmeras: o `sub` do
//! token é o ID do usuário na plataforma, e as câmeras dele são as que
//! `getChildVehicle` lista.

use std::sync::Arc;

use super::BsjClient;
use crate::Error;
use crate::server::access::{BoxFuture, DeviceAccess, is_valid_device_id};

pub struct BsjDeviceAccess {
    client: Arc<BsjClient>,
}

impl BsjDeviceAccess {
    pub fn new(client: Arc<BsjClient>) -> Self {
        Self { client }
    }
}

impl DeviceAccess for BsjDeviceAccess {
    fn devices_for<'a>(
        &'a self,
        user_id: &'a str,
    ) -> BoxFuture<'a, crate::Result<Arc<Vec<String>>>> {
        Box::pin(async move {
            // O ID na BSJ é numérico. Outra coisa não é um usuário dela.
            let Ok(user_id) = user_id.parse::<i64>() else {
                return Ok(Arc::new(Vec::new()));
            };
            let vehicles = match self.client.child_vehicles(user_id).await {
                Ok(v) => v,
                // Usuário fora da árvore da conta principal: sem câmeras.
                Err(Error::Unauthorized(_) | Error::EmptyData) => Vec::new(),
                Err(e) => return Err(e),
            };
            let mut ids: Vec<String> = vehicles
                .into_iter()
                .filter_map(|v| v.terminal_no)
                .filter(|id| {
                    let ok = is_valid_device_id(id);
                    if !ok {
                        tracing::warn!("ID de câmera inválido ignorado na lista da plataforma");
                    }
                    ok
                })
                .collect();
            ids.sort();
            ids.dedup();
            Ok(Arc::new(ids))
        })
    }
}
