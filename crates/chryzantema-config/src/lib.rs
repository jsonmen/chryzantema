use directories::ProjectDirs;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const CONFIG_FILE_NAME: &'static str = "chryzantema.toml";
pub static PUBLIC_SERVER_CONFIG: OnceLock<PublicServerConfig> = OnceLock::new();
static PROJECT_DIRS: OnceLock<Option<ProjectDirs>> = OnceLock::new();

#[derive(Debug, Deserialize)]
#[serde(default)]
struct ServerConfig {
    socket_path: PathBuf,
    wasm_plugins_path: PathBuf,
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
    server: ServerConfig,
    pub petal: HashMap<String, HashMap<String, config::Value>>,
}
impl ChryzantemaConfig {
    pub fn init_public_server_config(&self) -> anyhow::Result<()> {
        PUBLIC_SERVER_CONFIG
            .set(PublicServerConfig {
                socket_path: self.server.socket_path.clone(),
            })
            .map_err(|_| anyhow::anyhow!("Public server config was initialized before"))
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
