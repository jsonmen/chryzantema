use crate::utils::{plugin_cache_root, resolve_path_within_root};
use chryzantema_error::{HostOperation, PetalError};
use std::path::{Path, PathBuf};
use tokio::fs;

// ============================================================================
// Cache File Operations
// ============================================================================

pub async fn write_cache_file(
    plugin_name: &str,
    filename: &str,
    content: &str,
) -> Result<PathBuf, PetalError> {
    let root = plugin_cache_root(plugin_name)?;
    let safe_path = resolve_path_within_root(&root, Path::new(filename), false).await?;

    if let Some(parent) = safe_path.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Write {
                    path: parent.to_string_lossy().to_string(),
                    source: Some(e),
                },
                message: "Failed to create parent directory for cache file".to_string(),
            })?;
    }

    fs::write(&safe_path, content.as_bytes())
        .await
        .map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Write {
                path: safe_path.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to write content to cache file".to_string(),
        })?;

    Ok(safe_path)
}

pub async fn read_cache_file(plugin_name: &str, filename: &str) -> Result<String, PetalError> {
    let root = plugin_cache_root(plugin_name)?;
    let safe_path = resolve_path_within_root(&root, Path::new(filename), true).await?;

    fs::read_to_string(&safe_path)
        .await
        .map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Read {
                path: safe_path.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to read cache file from disk".to_string(),
        })
}

pub async fn delete_cache_file(plugin_name: &str, filename: &str) -> Result<(), PetalError> {
    let root = plugin_cache_root(plugin_name)?;
    let safe_path = resolve_path_within_root(&root, Path::new(filename), true).await?;

    fs::remove_file(&safe_path)
        .await
        .map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Write {
                path: safe_path.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to delete cache file from disk".to_string(),
        })
}

// ============================================================================
// General File Operations (Scoped to an explicit allowed_root)
// ============================================================================

pub async fn write_file(
    allowed_root: &Path,
    path: &Path,
    content: &[u8],
) -> Result<PathBuf, PetalError> {
    let safe_path = resolve_path_within_root(allowed_root, path, false).await?;

    if let Some(parent) = safe_path.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Write {
                    path: parent.to_string_lossy().to_string(),
                    source: Some(e),
                },
                message: "Failed to create parent directories".to_string(),
            })?;
    }

    fs::write(&safe_path, content)
        .await
        .map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Write {
                path: safe_path.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to write file".to_string(),
        })?;

    Ok(safe_path)
}

pub async fn read_file(allowed_root: &Path, path: &Path) -> Result<Vec<u8>, PetalError> {
    let safe_path = resolve_path_within_root(allowed_root, path, true).await?;

    fs::read(&safe_path)
        .await
        .map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Read {
                path: safe_path.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to read file".to_string(),
        })
}

pub async fn delete_file(allowed_root: &Path, path: &Path) -> Result<(), PetalError> {
    let safe_path = resolve_path_within_root(allowed_root, path, true).await?;

    let metadata =
        fs::symlink_metadata(&safe_path)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Read {
                    path: safe_path.to_string_lossy().to_string(),
                    source: Some(e),
                },
                message: "Failed to inspect file metadata before deletion".to_string(),
            })?;

    if metadata.is_dir() {
        return Err(PetalError::Custom(format!(
            "Target '{}' is a directory; refusing file deletion",
            safe_path.display()
        )));
    }

    fs::remove_file(&safe_path)
        .await
        .map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Write {
                path: safe_path.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to delete file".to_string(),
        })
}
