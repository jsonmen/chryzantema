mod chryzantema;
mod client;
mod ops;
mod server;

pub use chryzantema::ChryzantemaConfig;
pub use client::ClientConfig;
use directories::ProjectDirs;
pub use ops::{
    get_cache_dir, get_config, get_config_dir, get_data_dir, get_default_config_path,
    get_runtime_dir, public_server_config,
};
pub use server::{PublicServerConfig, ServerConfig};
use std::sync::OnceLock;

pub(crate) static PUBLIC_SERVER_CONFIG: OnceLock<PublicServerConfig> = OnceLock::new();
pub(crate) static PROJECT_DIRS: OnceLock<Option<ProjectDirs>> = OnceLock::new();

pub const MCP_FILENAME: &'static str = "mcp.json";
pub const CORE_VERSION: &'static str = env!("CARGO_PKG_VERSION");
