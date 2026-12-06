use crate::error::ClientError;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ClientConfig {
    event_channel_size: usize,
    stream_channel_size: usize,
    event_ttl_sec: usize,
    concurent_streams: usize,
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
        Self {
            event_channel_size: 128,
            stream_channel_size: 64,
            event_ttl_sec: 600,
            concurent_streams: 5,
        }
    }
}
