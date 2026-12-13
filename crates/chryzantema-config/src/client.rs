use chryzantema_error::ClientError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ClientConfig {
    pub event_channel_size: usize,
    pub stream_channel_size: usize,
    pub event_cache_size: u64,
    pub event_ttl_sec: u64,
    pub concurrent_streams: usize,
    pub default_inference: String,
    pub chat_manager_petal: String,
    pub model_manager_petal: String,
}

impl ClientConfig {
    pub fn from_file<P: AsRef<Path>>(config_path: P, prefix: &str) -> Result<Self, ClientError> {
        let settings = config::Config::builder()
            .add_source::<config::File<config::FileSourceFile, config::FileFormat>>(
                PathBuf::from(config_path.as_ref()).into(),
            )
            .add_source(config::Environment::with_prefix(prefix))
            .build()
            .map_err(|e| ClientError::Custom(format!("Failed to build chryzantema config: {e}")))?;
        let config: ClientConfig = settings.try_deserialize().map_err(|e| {
            ClientError::Custom(format!("Failed to deserialize chryzantema config: {e}"))
        })?;
        Ok(config)
    }
}

impl Default for ClientConfig {
    fn default() -> Self {
        let default_inference = if cfg!(llama_cpp) && !cfg!(openai_api) {
            String::from("llama-cpp")
        } else {
            String::from("openai-api")
        };
        Self {
            event_channel_size: 128,
            stream_channel_size: 64,
            event_cache_size: 128,
            event_ttl_sec: 600,
            concurrent_streams: 5,
            default_inference,
            chat_manager_petal: String::from("chat_manager"),
            model_manager_petal: String::from("model_manager"),
        }
    }
}
