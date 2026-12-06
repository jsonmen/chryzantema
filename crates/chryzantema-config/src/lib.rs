use chryzantema_error::ChryzantemaError;
use chryzantema_proto::{PetalConfig, ResolvedConfig};
use directories::ProjectDirs;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const CONFIG_FILENAME: &'static str = "chryzantema.toml";
pub const MCP_FILENAME: &'static str = "mcp.json";
pub const CORE_VERSION: &'static str = env!("CARGO_PKG_VERSION");
static PUBLIC_SERVER_CONFIG: OnceLock<PublicServerConfig> = OnceLock::new();
static PROJECT_DIRS: OnceLock<Option<ProjectDirs>> = OnceLock::new();

pub const DEFAULT_MAX_CONCURRENT_PLUGINS: usize = 16;
pub const DEFAULT_STREAM_BUFFER_SIZE: usize = 32;
pub const DEFAULT_STREAM_CHANNEL_SIZE: usize = 16;
pub const DEFAULT_EVENT_CHANNEL_CAPACITY: usize = 32;
pub const DEFAULT_EVENT_RESPONSE_CHANNEL_CAPACITY: usize = 32;
pub const DEFAULT_SPECIAL_EVENT_CHANNEL_CAPACITY: usize = 32;

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub socket_path: PathBuf,
    pub wasm_plugins_path: PathBuf,
    pub mcp_config_path: PathBuf,
    pub max_concurrent_plugins: usize,
    pub stream_buffer_size: usize,
    pub stream_channel_size: usize,
    pub event_channel_capacity: usize,
    pub event_response_channel_capacity: usize,
    pub special_event_channel_capacity: usize,
    pub version: String,
}

#[derive(Debug, Clone)]
pub struct PublicServerConfig {
    pub socket_path: PathBuf,
    pub version: String,
    pub max_concurrent_plugins: usize,
    pub stream_buffer_size: usize,
    pub stream_channel_size: usize,
}

/// Read-only access to the initialized public server configuration.
pub fn public_server_config() -> Option<&'static PublicServerConfig> {
    PUBLIC_SERVER_CONFIG.get()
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
            max_concurrent_plugins: DEFAULT_MAX_CONCURRENT_PLUGINS,
            stream_buffer_size: DEFAULT_STREAM_BUFFER_SIZE,
            stream_channel_size: DEFAULT_STREAM_CHANNEL_SIZE,
            event_channel_capacity: DEFAULT_EVENT_CHANNEL_CAPACITY,
            event_response_channel_capacity: DEFAULT_EVENT_RESPONSE_CHANNEL_CAPACITY,
            special_event_channel_capacity: DEFAULT_SPECIAL_EVENT_CHANNEL_CAPACITY,
            version: CORE_VERSION.to_string(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ChryzantemaConfig {
    #[serde(default)]
    pub server: ServerConfig,
    pub petal: HashMap<String, HashMap<String, serde_json::Value>>,
}

impl ChryzantemaConfig {
    pub fn init_public_server_config(&self) -> Result<(), ChryzantemaError> {
        PUBLIC_SERVER_CONFIG
            .set(PublicServerConfig {
                socket_path: self.server.socket_path.clone(),
                max_concurrent_plugins: self.server.max_concurrent_plugins,
                stream_buffer_size: self.server.stream_buffer_size,
                stream_channel_size: self.server.stream_channel_size,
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

fn get_project_dirs() -> Result<&'static ProjectDirs, ChryzantemaError> {
    PROJECT_DIRS
        .get_or_init(|| ProjectDirs::from("org", "jsonmen", "chryzantema"))
        .as_ref()
        .ok_or_else(|| {
            ChryzantemaError::Custom(
                "Failed to determine project directories (is the home directory missing?)"
                    .to_string(),
            )
        })
}

pub fn get_data_dir() -> Result<PathBuf, ChryzantemaError> {
    let dirs = get_project_dirs()?;
    let data_dir = dirs.data_dir();

    fs::create_dir_all(data_dir).map_err(|e| {
        ChryzantemaError::Custom(format!(
            "Failed to create data dir {}: {e}",
            data_dir.display()
        ))
    })?;

    Ok(data_dir.to_path_buf())
}

pub fn get_config_dir() -> Result<PathBuf, ChryzantemaError> {
    let dirs = get_project_dirs()?;
    let config_dir = dirs.config_dir();

    fs::create_dir_all(config_dir).map_err(|e| {
        ChryzantemaError::Custom(format!(
            "Failed to create config dir {}: {e}",
            config_dir.display()
        ))
    })?;

    Ok(config_dir.to_path_buf())
}

pub fn get_runtime_dir() -> Result<PathBuf, ChryzantemaError> {
    let dirs = PROJECT_DIRS.get_or_init(|| ProjectDirs::from("org", "jsonmen", "chryzantema"));

    let runtime_dir = dirs
        .as_ref()
        .and_then(|d| d.runtime_dir())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("chryzantema"));

    fs::create_dir_all(&runtime_dir).map_err(|e| {
        ChryzantemaError::Custom(format!(
            "Failed to create runtime dir {}: {e}",
            runtime_dir.display()
        ))
    })?;

    Ok(runtime_dir)
}

pub fn get_cache_dir() -> Result<PathBuf, ChryzantemaError> {
    let dirs = get_project_dirs()?;
    let cache_dir = dirs.cache_dir();

    fs::create_dir_all(cache_dir).map_err(|e| {
        ChryzantemaError::Custom(format!(
            "Failed to create cache dir {}: {e}",
            cache_dir.display()
        ))
    })?;

    Ok(cache_dir.to_path_buf())
}

pub fn get_config_file() -> Result<PathBuf, ChryzantemaError> {
    let mut config_file = PathBuf::new();
    config_file.push(get_config_dir()?);
    config_file.push(CONFIG_FILENAME);
    Ok(config_file)
}

pub fn get_socket_path() -> Result<PathBuf, ChryzantemaError> {
    let config_file = get_config_file()?;
    let settings = config::Config::builder()
        .add_source::<config::File<config::FileSourceFile, config::FileFormat>>(config_file.into())
        .add_source(config::Environment::with_prefix("CHRYZANTEMA"))
        .build()
        .map_err(|e| {
            ChryzantemaError::Custom(format!("Failed to build chryzantema config: {e}"))
        })?;
    let config: ChryzantemaConfig = settings.try_deserialize().map_err(|e| {
        ChryzantemaError::Custom(format!("Failed to deserialize chryzantema config: {e}"))
    })?;
    Ok(config.server.socket_path)
}
pub fn get_core_version() -> Result<String, ChryzantemaError> {
    let config_file = get_config_file()?;
    let settings = config::Config::builder()
        .add_source::<config::File<config::FileSourceFile, config::FileFormat>>(config_file.into())
        .add_source(config::Environment::with_prefix("CHRYZANTEMA"))
        .build()
        .map_err(|e| {
            ChryzantemaError::Custom(format!("Failed to build chryzantema config: {e}"))
        })?;
    let config: ChryzantemaConfig = settings.try_deserialize().map_err(|e| {
        ChryzantemaError::Custom(format!("Failed to deserialize chryzantema config: {e}"))
    })?;
    Ok(config.server.version.clone())
}
