use crate::{ClientConfig, PUBLIC_SERVER_CONFIG, PublicServerConfig, ServerConfig};
use chryzantema_error::ChryzantemaError;
use chryzantema_proto::{PetalConfig, ResolvedConfig};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct ChryzantemaConfig {
    pub server: ServerConfig,
    pub client: ClientConfig,
    pub petal: HashMap<String, HashMap<String, serde_json::Value>>,
}

impl ChryzantemaConfig {
    pub fn init_public_server_config(&self) -> Result<(), ChryzantemaError> {
        PUBLIC_SERVER_CONFIG
            .set(PublicServerConfig {
                socket_path: self.server.socket_path.clone(),
                max_concurrent_wasm_plugins: self.server.max_concurrent_wasm_plugins,
                stream_buffer_size: self.server.stream_buffer_size,
                stream_channel_size: self.server.stream_channel_size,
                petal_event_delimiter: self.server.petal_event_delimiter.clone(),
                version: self.server.version.clone(),
            })
            .map_err(|_| {
                ChryzantemaError::Custom("Public server config was initialized before".to_string())
            })
    }

    pub fn resolve_config(
        &self,
        name: &str,
        default_config: Option<PetalConfig>,
    ) -> Option<ResolvedConfig> {
        let default_petal = default_config?;

        let mut resolved_values = HashMap::new();
        for (key, config_val) in default_petal.config_values {
            resolved_values.insert(key, config_val.default_value);
        }

        if let Some(user_settings) = self.petal.get(name) {
            for (key, user_val) in user_settings {
                resolved_values.insert(key.clone(), user_val.clone());
            }
        }

        Some(ResolvedConfig {
            values: resolved_values,
        })
    }
}
impl Default for ChryzantemaConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig::default(),
            client: ClientConfig::default(),
            petal: HashMap::new(),
        }
    }
}
