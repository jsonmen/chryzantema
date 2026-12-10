use crate::{ChryzantemaConfig, PROJECT_DIRS, PUBLIC_SERVER_CONFIG, PublicServerConfig};
use chryzantema_error::ChryzantemaError;
use directories::ProjectDirs;
use std::fs;
use std::path::{Path, PathBuf};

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

/// Read-only access to the initialized public server configuration.
pub fn public_server_config() -> Option<&'static PublicServerConfig> {
    PUBLIC_SERVER_CONFIG.get()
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
pub fn get_config<P: AsRef<Path>>(
    config_path: P,
    env_prefix: &str,
) -> Result<ChryzantemaConfig, ChryzantemaError> {
    let settings = config::Config::builder()
        .add_source::<config::File<config::FileSourceFile, config::FileFormat>>(
            config_path.as_ref().into(),
        )
        .add_source(config::Environment::with_prefix(env_prefix))
        .build()?;
    let config: ChryzantemaConfig = settings.try_deserialize()?;
    Ok(config)
}

pub fn get_default_config_path() -> Result<PathBuf, ChryzantemaError> {
    let mut default_config_path = get_config_dir()?;
    default_config_path.push("chryzantema.toml");
    Ok(default_config_path)
}
