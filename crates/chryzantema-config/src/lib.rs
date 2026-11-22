use chryzantema_error::ChryzantemaError;
use chryzantema_proto::{PetalConfig, ResolvedConfig};
use directories::ProjectDirs;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const CONFIG_FILENAME: &'static str = "chryzantema.toml";
pub static PUBLIC_SERVER_CONFIG: OnceLock<PublicServerConfig> = OnceLock::new();
static PROJECT_DIRS: OnceLock<Option<ProjectDirs>> = OnceLock::new();

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub socket_path: PathBuf,
    pub wasm_plugins_path: PathBuf,
}
pub struct PublicServerConfig {
    pub socket_path: PathBuf,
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

        Self {
            socket_path,
            wasm_plugins_path,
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
            })
            .map_err(|_| {
                ChryzantemaError::Custom("Public server config was initialized before".to_string())
            })
    }

    /// Resolves a single plugin/petal configuration by consuming its default schema (if present)
    /// and merging any user-provided settings from `chryzantema.toml`.
    pub fn resolve_config(
        &self,
        name: &str,
        default_config: Option<PetalConfig>,
    ) -> Option<ResolvedConfig> {
        // If there is no default config for this plugin, return None
        let default_petal = default_config?;

        // Consume the default config's values directly (no cloning needed)
        let mut resolved_values = HashMap::new();
        for (key, config_val) in default_petal.config_values {
            resolved_values.insert(key, config_val.default_value);
        }

        // Override with user-provided settings if they exist for this petal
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
