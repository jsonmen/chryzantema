use chryzantema_config::get_cache_dir;
use chryzantema_error::{HostOperation, PetalError};
use extism::{CurrentPlugin, UserData, Val};
use futures_util::StreamExt;
use std::fs::{self, File};
use std::io::Write;
use tokio::fs::File as AsyncFile;
use tokio::io::AsyncWriteExt;

pub(crate) fn download_hf_model_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    _user_data: UserData<()>,
) -> Result<(), extism::Error> {
    let repo_path: String = plugin
        .memory_get_val(&inputs[0])
        .map_err(|e| PetalError::Custom(format!("Failed to read repo_path from memory: {}", e)))?;
    let filename: String = plugin
        .memory_get_val(&inputs[1])
        .map_err(|e| PetalError::Custom(format!("Failed to read filename from memory: {}", e)))?;

    let url = format!(
        "https://huggingface.co/{}/resolve/main/{}",
        repo_path, filename
    );

    let cache_dir = get_cache_dir().map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Custom {
            name: "get_cache_dir".to_string(),
            source: Some(Box::new(e)),
        },
        message: "Failed to resolve cache directory".to_string(),
    })?;

    let local_dir = cache_dir.join("models");
    let local_filepath = local_dir.join(&filename);

    if local_filepath.exists() {
        let path_str = local_filepath.to_string_lossy().to_string();
        plugin
            .memory_set_val(&mut outputs[0], path_str)
            .map_err(|e| {
                PetalError::Custom(format!("Failed to write path to output memory: {}", e))
            })?;
        return Ok(());
    }

    fs::create_dir_all(&local_dir).map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Write {
            path: local_dir.to_string_lossy().to_string(),
            source: Some(e),
        },
        message: "Failed to create models cache directory".to_string(),
    })?;

    let temp_filepath = local_dir.join(format!("{}.tmp", filename));

    let handle = tokio::runtime::Handle::current();
    handle.block_on(async {
        let response = reqwest::get(&url)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Http {
                    method: "GET".to_string(),
                    url: url.clone(),
                    source: Some(Box::new(e)),
                },
                message: "HuggingFace model download request failed".to_string(),
            })?;

        if !response.status().is_success() {
            return Err(PetalError::HostFunction {
                operation: HostOperation::Http {
                    method: "GET".to_string(),
                    url: url.clone(),
                    source: None,
                },
                message: format!(
                    "Failed to download model file. Status: {}",
                    response.status()
                ),
            });
        }

        let mut file =
            AsyncFile::create(&temp_filepath)
                .await
                .map_err(|e| PetalError::HostFunction {
                    operation: HostOperation::Write {
                        path: temp_filepath.to_string_lossy().to_string(),
                        source: Some(e),
                    },
                    message: "Failed to create temporary model file".to_string(),
                })?;

        let mut stream = response.bytes_stream();

        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Http {
                    method: "GET".to_string(),
                    url: url.clone(),
                    source: Some(Box::new(e)),
                },
                message: "Error reading data stream chunk from HuggingFace".to_string(),
            })?;

            file.write_all(&bytes[..])
                .await
                .map_err(|e| PetalError::HostFunction {
                    operation: HostOperation::Write {
                        path: temp_filepath.to_string_lossy().to_string(),
                        source: Some(e),
                    },
                    message: "Failed to write data chunk to temporary file".to_string(),
                })?;
        }

        file.flush().await.map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Write {
                path: temp_filepath.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to flush temporary model file".to_string(),
        })?;

        Ok::<(), PetalError>(())
    })?;

    fs::rename(&temp_filepath, &local_filepath).map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Write {
            path: local_filepath.to_string_lossy().to_string(),
            source: Some(e),
        },
        message: "Failed to rename temporary file to target path".to_string(),
    })?;

    let path_str = local_filepath.to_string_lossy().to_string();
    plugin
        .memory_set_val(&mut outputs[0], path_str)
        .map_err(|e| PetalError::Custom(format!("Failed to write output path to memory: {}", e)))?;

    Ok(())
}

pub(crate) fn write_cache_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    _outputs: &mut [Val],
    _user_data: UserData<()>,
) -> Result<(), extism::Error> {
    let filename: String = plugin
        .memory_get_val(&inputs[0])
        .map_err(|e| PetalError::Custom(format!("Failed to read filename from memory: {}", e)))?;
    let file_content: String = plugin.memory_get_val(&inputs[1]).map_err(|e| {
        PetalError::Custom(format!("Failed to read file content from memory: {}", e))
    })?;

    let plugin_name = plugin
        .manifest()
        .config
        .get("name")
        .cloned()
        .unwrap_or_else(|| plugin.id().to_string());

    let cache_dir = get_cache_dir().map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Custom {
            name: "get_cache_dir".to_string(),
            source: Some(Box::new(e)),
        },
        message: "Failed to retrieve cache directory".to_string(),
    })?;

    let local_filepath = cache_dir.join(&plugin_name).join(&filename);

    if let Some(parent) = local_filepath.parent() {
        fs::create_dir_all(parent).map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Write {
                path: parent.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to create parent directory for cache file".to_string(),
        })?;
    }

    let mut file = File::create(&local_filepath).map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Write {
            path: local_filepath.to_string_lossy().to_string(),
            source: Some(e),
        },
        message: "Failed to create cache file on disk".to_string(),
    })?;

    file.write_all(file_content.as_bytes())
        .map_err(|e| PetalError::HostFunction {
            operation: HostOperation::Write {
                path: local_filepath.to_string_lossy().to_string(),
                source: Some(e),
            },
            message: "Failed to write content to cache file".to_string(),
        })?;

    Ok(())
}

pub(crate) fn read_cache_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    _user_data: UserData<()>,
) -> Result<(), extism::Error> {
    let filename: String = plugin
        .memory_get_val(&inputs[0])
        .map_err(|e| PetalError::Custom(format!("Failed to read filename from memory: {}", e)))?;

    let plugin_name = plugin
        .manifest()
        .config
        .get("name")
        .cloned()
        .unwrap_or_else(|| plugin.id().to_string());

    let cache_dir = get_cache_dir().map_err(|e| PetalError::HostFunction {
        operation: HostOperation::Custom {
            name: "get_cache_dir".to_string(),
            source: Some(Box::new(e)),
        },
        message: "Failed to retrieve cache directory".to_string(),
    })?;

    let local_filepath = cache_dir.join(&plugin_name).join(&filename);

    let file_content = match fs::read_to_string(&local_filepath) {
        Ok(content) => content,
        Err(e) => {
            return Err(PetalError::HostFunction {
                operation: HostOperation::Read {
                    path: local_filepath.to_string_lossy().to_string(),
                    source: Some(e),
                },
                message: "Failed to read cache file from disk".to_string(),
            }
            .into());
        }
    };

    plugin
        .memory_set_val(&mut outputs[0], file_content)
        .map_err(|e| {
            PetalError::Custom(format!(
                "Failed to write file content to output memory: {}",
                e
            ))
        })?;

    Ok(())
}

pub(crate) fn http_request_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    _user_data: UserData<()>,
) -> Result<(), extism::Error> {
    let url: String = plugin
        .memory_get_val(&inputs[0])
        .map_err(|e| PetalError::Custom(format!("Failed to read URL from memory: {}", e)))?;

    let handle = tokio::runtime::Handle::current();
    let response_body = handle.block_on(async {
        let response = reqwest::get(&url)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Http {
                    method: "GET".to_string(),
                    url: url.clone(),
                    source: Some(Box::new(e)),
                },
                message: "HTTP GET request failed".to_string(),
            })?;

        if !response.status().is_success() {
            return Err(PetalError::HostFunction {
                operation: HostOperation::Http {
                    method: "GET".to_string(),
                    url: url.clone(),
                    source: None,
                },
                message: format!("HTTP request returned error status: {}", response.status()),
            });
        }

        let body = response
            .text()
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Http {
                    method: "GET".to_string(),
                    url: url.clone(),
                    source: Some(Box::new(e)),
                },
                message: "Failed to decode HTTP response body as text".to_string(),
            })?;

        Ok::<String, PetalError>(body)
    })?;

    plugin
        .memory_set_val(&mut outputs[0], response_body)
        .map_err(|e| {
            PetalError::Custom(format!(
                "Failed to write response body to output memory: {}",
                e
            ))
        })?;

    Ok(())
}
