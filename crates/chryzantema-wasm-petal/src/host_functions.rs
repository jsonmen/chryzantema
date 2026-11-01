use chryzantema_config::get_cache_dir;
use extism::{CurrentPlugin, Error, UserData, Val};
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
) -> Result<(), Error> {
    let repo_path: String = plugin.memory_get_val(&inputs[0])?;
    let filename: String = plugin.memory_get_val(&inputs[1])?;

    let url = format!(
        "https://huggingface.co/{}/resolve/main/{}",
        repo_path, filename
    );
    let local_dir = get_cache_dir().unwrap().join("models");
    let local_filepath = local_dir.join(&filename);

    if local_filepath.exists() {
        let path_str = local_filepath.to_string_lossy().to_string();
        plugin.memory_set_val(&mut outputs[0], path_str)?;
        return Ok(());
    }

    fs::create_dir_all(&local_dir)?;

    let temp_filepath = local_dir.join(format!("{}.tmp", filename));

    let handle = tokio::runtime::Handle::current();
    handle.block_on(async {
        let response = reqwest::get(&url).await?;
        if !response.status().is_success() {
            anyhow::bail!(
                "Failed to download model file. Status: {}",
                response.status()
            );
        }

        let mut file = AsyncFile::create(&temp_filepath).await?;
        let mut stream = response.bytes_stream();

        while let Some(chunk) = stream.next().await {
            let bytes = chunk?;
            file.write_all(&bytes[..]).await?;
        }

        file.flush().await?;
        Ok::<_, Error>(())
    })?;

    fs::rename(&temp_filepath, &local_filepath)?;

    let path_str = local_filepath.to_string_lossy().to_string();
    plugin.memory_set_val(&mut outputs[0], path_str)?;

    Ok(())
}

pub(crate) fn write_cache_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    _outputs: &mut [Val],
    _user_data: UserData<()>,
) -> Result<(), Error> {
    let filename: String = plugin.memory_get_val(&inputs[0])?;
    let file_content: String = plugin.memory_get_val(&inputs[1])?;

    let plugin_name = plugin
        .manifest()
        .config
        .get("name")
        .cloned()
        .unwrap_or_else(|| plugin.id().to_string());

    let local_filepath = get_cache_dir().unwrap().join(&plugin_name).join(&filename);

    if let Some(parent) = local_filepath.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut file = File::create(&local_filepath)?;
    file.write_all(file_content.as_bytes())?;

    Ok(())
}

pub(crate) fn read_cache_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    _user_data: UserData<()>,
) -> Result<(), Error> {
    let filename: String = plugin.memory_get_val(&inputs[0])?;

    let plugin_name = plugin
        .manifest()
        .config
        .get("name")
        .cloned()
        .unwrap_or_else(|| plugin.id().to_string());

    let local_filepath = get_cache_dir().unwrap().join(&plugin_name).join(&filename);

    let file_content = match fs::read_to_string(&local_filepath) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => anyhow::bail!("Failed to read cache file at {:?}: {}", local_filepath, e),
    };

    plugin.memory_set_val(&mut outputs[0], file_content)?;

    Ok(())
}

pub(crate) fn http_request_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    _user_data: UserData<()>,
) -> Result<(), Error> {
    let url: String = plugin.memory_get_val(&inputs[0])?;

    let handle = tokio::runtime::Handle::current();
    let response_body = handle.block_on(async {
        let response = reqwest::get(&url).await?;
        if !response.status().is_success() {
            anyhow::bail!("HTTP request failed. Status: {}", response.status());
        }

        let body = response.text().await?;
        Ok::<_, Error>(body)
    })?;

    plugin.memory_set_val(&mut outputs[0], response_body)?;

    Ok(())
}
