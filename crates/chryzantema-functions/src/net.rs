use crate::utils::{models_cache_root, resolve_path_within_root, validate_http_url};
use chryzantema_error::{HostOperation, PetalError};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::fs::{self, File as AsyncFile};
use tokio::io::AsyncWriteExt;

// ============================================================================
// Downloads (General & HuggingFace)
// ============================================================================

/// Streams a remote file from `url` atomically into `dest_path` inside `allowed_root`.
/// If `overwrite` is `false` and the file already exists, returns the existing path.
pub async fn download_file(
    url: &str,
    allowed_root: &Path,
    dest_path: &Path,
    overwrite: bool,
) -> Result<PathBuf, PetalError> {
    let parsed_url = validate_http_url(url)?;
    let safe_target = resolve_path_within_root(allowed_root, dest_path, false).await?;

    if !overwrite && fs::try_exists(&safe_target).await.unwrap_or(false) {
        return Ok(safe_target);
    }

    if let Some(parent) = safe_target.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Write {
                    path: parent.to_string_lossy().to_string(),
                    source: Some(e),
                },
                message: "Failed to create download destination directory".to_string(),
            })?;
    }

    let file_name = safe_target
        .file_name()
        .ok_or_else(|| PetalError::Custom("Destination path has no file name".to_string()))?
        .to_string_lossy();
    let temp_target =
        safe_target.with_file_name(format!(".{}.tmp.{}", file_name, std::process::id()));

    let download_result: Result<(), PetalError> = async {
        let response = reqwest::get(parsed_url)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Http {
                    method: "GET".to_string(),
                    url: url.to_string(),
                    source: Some(Box::new(e)),
                },
                message: "Download HTTP GET request failed".to_string(),
            })?;

        if !response.status().is_success() {
            return Err(PetalError::HostFunction {
                operation: HostOperation::Http {
                    method: "GET".to_string(),
                    url: url.to_string(),
                    source: None,
                },
                message: format!("Download failed with HTTP status: {}", response.status()),
            });
        }

        let mut file =
            AsyncFile::create(&temp_target)
                .await
                .map_err(|e| PetalError::HostFunction {
                    operation: HostOperation::Write {
                        path: temp_target.to_string_lossy().to_string(),
                        source: Some(e),
                    },
                    message: "Failed to create temporary download file".to_string(),
                })?;

        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Http {
                    method: "GET".to_string(),
                    url: url.to_string(),
                    source: Some(Box::new(e)),
                },
                message: "Error reading download stream chunk".to_string(),
            })?;

            file.write_all(&bytes)
                .await
                .map_err(|e| PetalError::HostFunction {
                    operation: HostOperation::Write {
                        path: temp_target.to_string_lossy().to_string(),
                        source: Some(e),
                    },
                    message: "Failed to write download chunk to temporary file".to_string(),
                })?;
        }

        file.flush().await.map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Write {
                path: temp_target.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to flush temporary download file".to_string(),
        })?;

        fs::rename(&temp_target, &safe_target)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Write {
                    path: safe_target.to_string_lossy().to_string(),
                    source: Some(e),
                },
                message: "Failed to atomically move temporary file to destination".to_string(),
            })?;

        Ok(())
    }
    .await;

    if download_result.is_err() {
        let _ = fs::remove_file(&temp_target).await;
    }

    download_result?;
    Ok(safe_target)
}

/// Downloads a file from a HuggingFace repository (`owner/repo`) into `<cache_dir>/models/<filename>`.
pub async fn download_hf_model(repo_path: &str, filename: &str) -> Result<PathBuf, PetalError> {
    // Basic validation of `owner/repo` shape
    let parts: Vec<&str> = repo_path.split('/').collect();
    if parts.len() != 2
        || parts[0].is_empty()
        || parts[1].is_empty()
        || parts.iter().any(|p| *p == "." || *p == "..")
    {
        return Err(PetalError::Custom(format!(
            "Invalid HuggingFace repository path '{}'; expected 'owner/repo'",
            repo_path
        )));
    }

    let models_dir = models_cache_root()?;
    let url = format!(
        "https://huggingface.co/{}/resolve/main/{}",
        repo_path, filename
    );

    download_file(&url, &models_dir, Path::new(filename), false).await
}

// ============================================================================
// HTTP Operations (GET and SEND)
// ============================================================================

#[derive(Debug, Clone)]
pub struct HttpResponseData {
    pub status: u16,
    pub body: String,
}

pub async fn http_get(url: &str) -> Result<String, PetalError> {
    let parsed_url = validate_http_url(url)?;

    let response = reqwest::get(parsed_url)
        .await
        .map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Http {
                method: "GET".to_string(),
                url: url.to_string(),
                source: Some(Box::new(e)),
            },
            message: "HTTP GET request failed".to_string(),
        })?;

    if !response.status().is_success() {
        return Err(PetalError::HostFunction {
            operation: HostOperation::Http {
                method: "GET".to_string(),
                url: url.to_string(),
                source: None,
            },
            message: format!("HTTP GET returned error status: {}", response.status()),
        });
    }

    response.text().await.map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Http {
            method: "GET".to_string(),
            url: url.to_string(),
            source: Some(Box::new(e)),
        },
        message: "Failed to decode HTTP GET response body as text".to_string(),
    })
}

pub async fn http_send(
    method: &str,
    url: &str,
    headers: Option<HashMap<String, String>>,
    body: Option<String>,
) -> Result<HttpResponseData, PetalError> {
    let parsed_url = validate_http_url(url)?;
    let http_method = reqwest::Method::from_bytes(method.trim().as_bytes())
        .map_err(|e| PetalError::Custom(format!("Invalid HTTP method '{}': {}", method, e)))?;

    let client = reqwest::Client::new();
    let mut request = client.request(http_method.clone(), parsed_url);

    if let Some(hdrs) = headers {
        for (k, v) in hdrs {
            request = request.header(&k, &v);
        }
    }

    if let Some(payload) = body {
        request = request.body(payload);
    }

    let response = request.send().await.map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Http {
            method: http_method.to_string(),
            url: url.to_string(),
            source: Some(Box::new(e)),
        },
        message: format!("HTTP {} request failed", http_method),
    })?;

    let status = response.status().as_u16();
    let response_body = response
        .text()
        .await
        .map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Http {
                method: http_method.to_string(),
                url: url.to_string(),
                source: Some(Box::new(e)),
            },
            message: "Failed to read HTTP response body".to_string(),
        })?;

    Ok(HttpResponseData {
        status,
        body: response_body,
    })
}
