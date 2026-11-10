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
        let dirs = ProjectDirs::from("org", "jsonmen", "chryzantema");

        let socket_path = dirs
            .as_ref()
            .and_then(|d| d.runtime_dir())
            .map(|p| p.join("chryzantema.sock"))
            .unwrap_or_else(|| std::env::temp_dir().join("chryzantema.sock"));

        let wasm_plugins_path = dirs
            .as_ref()
            .map(|d| d.data_dir().join("wasm_plugins"))
            .unwrap_or_else(|| std::env::temp_dir().join("./wasm_plugins"));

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
    pub fn init_public_server_config(&self) -> anyhow::Result<()> {
        PUBLIC_SERVER_CONFIG
            .set(PublicServerConfig {
                socket_path: self.server.socket_path.clone(),
            })
            .map_err(|_| anyhow::anyhow!("Public server config was initialized before"))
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

fn get_project_dirs() -> anyhow::Result<&'static ProjectDirs> {
    PROJECT_DIRS
        .get_or_init(|| ProjectDirs::from("org", "jsonmen", "chryzantema"))
        .as_ref()
        .ok_or_else(|| {
            anyhow::anyhow!(
                "Failed to determine project directories (is the home directory missing?)"
            )
        })
}

pub fn get_data_dir() -> anyhow::Result<PathBuf> {
    let dirs = get_project_dirs()?;
    let data_dir = dirs.data_dir();

    fs::create_dir_all(data_dir)?;

    Ok(data_dir.to_path_buf())
}

pub fn get_config_dir() -> anyhow::Result<PathBuf> {
    let dirs = get_project_dirs()?;
    let config_dir = dirs.config_dir();

    fs::create_dir_all(config_dir)?;

    Ok(config_dir.to_path_buf())
}

pub fn get_runtime_dir() -> anyhow::Result<PathBuf> {
    let dirs = PROJECT_DIRS.get_or_init(|| ProjectDirs::from("org", "jsonmen", "chryzantema"));

    let runtime_dir = dirs
        .as_ref()
        .and_then(|d| d.runtime_dir())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("chryzantema"));

    fs::create_dir_all(&runtime_dir)?;

    Ok(runtime_dir)
}

pub fn get_cache_dir() -> anyhow::Result<PathBuf> {
    let dirs = get_project_dirs()?;
    let cache_dir = dirs.cache_dir();

    fs::create_dir_all(cache_dir)?;

    Ok(cache_dir.to_path_buf())
}

pub fn get_config_file() -> anyhow::Result<PathBuf> {
    let mut config_file = PathBuf::new();
    config_file.push(get_config_dir().unwrap());
    config_file.push(CONFIG_FILENAME);
    Ok(config_file)
}

pub fn get_socket_path() -> anyhow::Result<PathBuf> {
    let config_file = get_config_file()?;
    let settings = config::Config::builder()
        .add_source::<config::File<config::FileSourceFile, config::FileFormat>>(config_file.into())
        .add_source(config::Environment::with_prefix("CHRYZANTEMA"))
        .build()
        .unwrap();
    let config: ChryzantemaConfig = settings.try_deserialize().unwrap();
    Ok(config.server.socket_path)
}
