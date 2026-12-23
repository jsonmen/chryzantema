use crate::{CORE_VERSION, MCP_FILENAME, get_config_dir, get_data_dir, get_runtime_dir};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub socket_path: PathBuf,
    pub wasm_plugins_path: PathBuf,
    pub mcp_config_path: PathBuf,
    pub max_concurrent_wasm_plugins: usize,
    pub stream_buffer_size: usize,
    pub stream_channel_size: usize,
    pub event_channel_capacity: usize,
    pub event_response_channel_capacity: usize,
    pub special_event_channel_capacity: usize,
    pub petal_event_delimiter: String,
    pub version: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        let socket_path = get_runtime_dir()
            .map_or(std::env::temp_dir().join("chryzantema.sock"), |p| {
                p.join("chryzantema.sock")
            });
        let wasm_plugins_path = get_data_dir()
            .map_or(std::env::temp_dir().join("wasm_plugins"), |p| {
                p.join("wasm_plugins")
            });
        let mcp_config_path = get_config_dir().map_or(
            std::env::temp_dir().join("chryzantema").join(MCP_FILENAME),
            |p| p.join(MCP_FILENAME),
        );

        Self {
            socket_path,
            wasm_plugins_path,
            mcp_config_path,
            max_concurrent_wasm_plugins: 16,
            stream_buffer_size: 32,
            stream_channel_size: 16,
            event_channel_capacity: 32,
            event_response_channel_capacity: 32,
            special_event_channel_capacity: 32,
            petal_event_delimiter: String::from("--"),
            version: CORE_VERSION.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PublicServerConfig {
    pub socket_path: PathBuf,
    pub version: String,
    pub max_concurrent_wasm_plugins: usize,
    pub stream_buffer_size: usize,
    pub stream_channel_size: usize,
    pub petal_event_delimiter: String,
}
