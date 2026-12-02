use chryzantema_config::get_cache_dir;
use chryzantema_error::{HostOperation, PetalError};
use std::path::{Component, Path, PathBuf};
use tokio::fs;

/// Resolves `rel_or_subpath` safely inside `root_dir`, preventing path traversal
/// (`../`) and symlink escapes.
///
/// - If `must_exist` is `true`, the target path must already exist after canonicalization.
/// - If `must_exist` is `false`, the deepest existing ancestor is canonicalized and
///   remaining path components are checked to stay strictly inside `canonical_root`.
pub async fn resolve_path_within_root(
    root_dir: &Path,
    target_path: &Path,
    must_exist: bool,
) -> Result<PathBuf, PetalError> {
    fs::create_dir_all(root_dir)
        .await
        .map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Write {
                path: root_dir.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to create root directory".to_string(),
        })?;

    let canonical_root =
        fs::canonicalize(root_dir)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Read {
                    path: root_dir.to_string_lossy().to_string(),
                    source: Some(e),
                },
                message: "Failed to canonicalize root directory".to_string(),
            })?;

    // Reject obvious null bytes
    if target_path.to_string_lossy().as_bytes().contains(&0) {
        return Err(PetalError::Custom(
            "Path contains invalid null byte".to_string(),
        ));
    }

    // Build a candidate path relative to root if relative, or check absolute path directly
    let candidate = if target_path.is_absolute() {
        target_path.to_path_buf()
    } else {
        canonical_root.join(target_path)
    };

    if must_exist {
        let canonical_target =
            fs::canonicalize(&candidate)
                .await
                .map_err(|e| PetalError::HostFunction {
                    operation: HostOperation::Read {
                        path: candidate.to_string_lossy().to_string(),
                        source: Some(e),
                    },
                    message: "Failed to canonicalize target path".to_string(),
                })?;

        if !canonical_target.starts_with(&canonical_root) {
            return Err(PetalError::Custom(format!(
                "Path '{}' escapes allowed root '{}'",
                canonical_target.display(),
                canonical_root.display()
            )));
        }
        return Ok(canonical_target);
    }

    // For paths that may not exist yet (e.g., new file to write or download target):
    // Walk up until an existing ancestor is found, canonicalize it, then re-append remaining parts.
    let mut existing_ancestor = candidate.clone();
    let mut suffix_components: Vec<std::ffi::OsString> = Vec::new();

    while !fs::try_exists(&existing_ancestor).await.unwrap_or(false) {
        let file_name = match existing_ancestor.file_name() {
            Some(name) => name.to_os_string(),
            None => {
                return Err(PetalError::Custom(format!(
                    "Invalid target path '{}'",
                    target_path.display()
                )));
            }
        };
        suffix_components.push(file_name);

        match existing_ancestor.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => {
                existing_ancestor = parent.to_path_buf();
            }
            _ => break,
        }
    }

    let canonical_ancestor = if fs::try_exists(&existing_ancestor).await.unwrap_or(false) {
        fs::canonicalize(&existing_ancestor)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Read {
                    path: existing_ancestor.to_string_lossy().to_string(),
                    source: Some(e),
                },
                message: "Failed to canonicalize ancestor directory".to_string(),
            })?
    } else {
        canonical_root.clone()
    };

    let mut resolved = canonical_ancestor;
    for part in suffix_components.into_iter().rev() {
        for comp in Path::new(&part).components() {
            match comp {
                Component::Normal(c) => resolved.push(c),
                Component::CurDir => {}
                Component::ParentDir => {
                    if !resolved.pop() || !resolved.starts_with(&canonical_root) {
                        return Err(PetalError::Custom(
                            "Parent directory traversal escapes allowed root".to_string(),
                        ));
                    }
                }
                _ => {
                    return Err(PetalError::Custom(
                        "Unsupported path component in target path".to_string(),
                    ));
                }
            }
        }
    }

    if !resolved.starts_with(&canonical_root) {
        return Err(PetalError::Custom(format!(
            "Resolved path '{}' escapes allowed root '{}'",
            resolved.display(),
            canonical_root.display()
        )));
    }

    Ok(resolved)
}

pub(crate) fn validate_http_url(url: &str) -> Result<reqwest::Url, PetalError> {
    let parsed = reqwest::Url::parse(url).map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Http {
            method: "VALIDATE".to_string(),
            url: url.to_string(),
            source: None,
        },
        message: format!("Invalid URL '{}': {}", url, e),
    })?;

    match parsed.scheme() {
        "http" | "https" => Ok(parsed),
        other => Err(PetalError::HostFunction {
            operation: HostOperation::Http {
                method: "VALIDATE".to_string(),
                url: url.to_string(),
                source: None,
            },
            message: format!(
                "Unsupported URL scheme '{}'; only http/https allowed",
                other
            ),
        }),
    }
}

pub(crate) fn plugin_cache_root(plugin_name: &str) -> Result<PathBuf, PetalError> {
    let sanitized_name: String = plugin_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();

    if sanitized_name.is_empty() || sanitized_name == "." || sanitized_name == ".." {
        return Err(PetalError::Custom("Invalid plugin name".to_string()));
    }

    let cache_dir = get_cache_dir().map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Custom {
            name: "get_cache_dir".to_string(),
            source: Some(Box::new(e)),
        },
        message: "Failed to resolve cache directory".to_string(),
    })?;

    Ok(cache_dir.join(sanitized_name))
}

pub(crate) fn models_cache_root() -> Result<PathBuf, PetalError> {
    let cache_dir = get_cache_dir().map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Custom {
            name: "get_cache_dir".to_string(),
            source: Some(Box::new(e)),
        },
        message: "Failed to resolve cache directory".to_string(),
    })?;

    Ok(cache_dir.join("models"))
}
