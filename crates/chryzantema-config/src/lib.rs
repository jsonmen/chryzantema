use config::{Config, File};
use directories::ProjectDirs;
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;

pub fn initialize_environment() -> std::io::Result<()> {
    let dirs = ProjectDirs::from("org", "jsonmen", "chryzantema").ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Could not determine project directories",
        )
    })?;

    // 1. Handle Persistent Data Directory (for WASM plugins)
    let data_dir = dirs.data_dir().join("wasm_plugins");
    if !data_dir.exists() {
        fs::create_dir_all(&data_dir)?;
        println!("Created data directory at: {:?}", data_dir);
    }

    // 2. Handle Volatile Runtime Directory (for UNIX sockets)
    // Fallback to temp_dir if runtime_dir is not supported by the OS (e.g., Windows)
    let runtime_dir = dirs
        .runtime_dir()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(std::env::temp_dir);

    if !runtime_dir.exists() {
        fs::create_dir_all(&runtime_dir)?;
        println!("Created runtime directory at: {:?}", runtime_dir);
    }

    Ok(())
}
pub fn get_socket_path() -> anyhow::Result<PathBuf> {
    Ok(Settings::default().socket_path)
}
pub fn get_cache_dir() -> anyhow::Result<PathBuf> {
    let dirs = ProjectDirs::from("org", "jsonmen", "chryzantema").ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Could not determine project directories",
        )
    })?;
    let cache_dir = dirs.cache_dir();
    if !cache_dir.exists() {
        fs::create_dir_all(&cache_dir)?;
        println!("Created data directory at: {:?}", cache_dir);
    }
    Ok(cache_dir.to_path_buf())
}
#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub socket_path: PathBuf,
    pub wasm_plugins_path: PathBuf,
}

impl Default for Settings {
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
            .unwrap_or_else(|| std::path::PathBuf::from("./wasm_plugins"));

        Self {
            socket_path,
            wasm_plugins_path,
        }
    }
}

impl Settings {
    pub fn new() -> anyhow::Result<Self> {
        let s = Config::builder()
            .add_source(File::with_name("config").required(false))
            .build()?;

        s.try_deserialize()
            .map_err(|e| anyhow::anyhow!("Unable to load config: {e}"))
    }
}
