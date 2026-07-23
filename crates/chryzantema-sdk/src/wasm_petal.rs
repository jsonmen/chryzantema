use async_trait::async_trait;
use chryzantema_config::get_cache_dir;
use chryzantema_traits::DynamicPetal;
use chryzantema_types::Types;
use extism::{CurrentPlugin, Error, Function, Manifest, Plugin, UserData, Val, ValType, Wasm};
use futures_util::StreamExt;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::fs::File as AsyncFile;
use tokio::io::AsyncWriteExt;

pub struct WasmPetal {
    name: String,
    plugin: Arc<Mutex<Plugin>>,
}

pub fn download_hf_model_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    _user_data: UserData<()>,
) -> Result<(), Error> {
    // Decode incoming arguments from Wasm memory using Extism's native handler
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

    // Download to a .tmp file first to prevent partial downloads from caching if interupted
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

        // Stream chunks directly onto the disk as they arrive
        while let Some(chunk) = stream.next().await {
            let bytes = chunk?;
            file.write_all(&bytes[..]).await?;
        }

        file.flush().await?;
        Ok::<_, Error>(())
    })?;

    // Rename the temporary file to its final destination
    fs::rename(&temp_filepath, &local_filepath)?;

    // Safely write the return path back into the Wasm plugin's runtime memory
    let path_str = local_filepath.to_string_lossy().to_string();
    plugin.memory_set_val(&mut outputs[0], path_str)?;

    Ok(())
}

pub fn write_cache_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    _outputs: &mut [Val],
    _user_data: UserData<()>,
) -> Result<(), Error> {
    // Decode arguments from plugin memory space
    let filename: String = plugin.memory_get_val(&inputs[0])?;
    let file_content: String = plugin.memory_get_val(&inputs[1])?;

    // Now plugin.manifest() works perfectly without type mismatch!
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

pub fn read_cache_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    _user_data: UserData<()>,
) -> Result<(), Error> {
    // 1. Decode requested filename
    let filename: String = plugin.memory_get_val(&inputs[0])?;

    // 2. Resolve isolated path
    let plugin_name = plugin
        .manifest()
        .config
        .get("name")
        .cloned()
        .unwrap_or_else(|| plugin.id().to_string());

    let local_filepath = get_cache_dir().unwrap().join(&plugin_name).join(&filename);

    // 3. Read file contents or return empty string if file doesn't exist yet
    let file_content = match fs::read_to_string(&local_filepath) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => anyhow::bail!("Failed to read cache file at {:?}: {}", local_filepath, e),
    };

    // 4. Inject contents back into WASM memory
    plugin.memory_set_val(&mut outputs[0], file_content)?;

    Ok(())
}

impl WasmPetal {
    pub fn new<P: AsRef<Path>>(name: &str, wasm_path: P) -> anyhow::Result<Self> {
        // --- Register Host Function: download_hf_model ---
        let download_hf_model = Function::new(
            "download_hf_model",
            vec![ValType::I64, ValType::I64], // (repo_path, filename)
            vec![ValType::I64],               // Returns local file path string
            UserData::new(()),
            download_hf_model_cb,
        );

        // --- Register Host Function: read_cache_file ---
        let read_cache_file = Function::new(
            "read_cache_file",
            vec![ValType::I64], // (filename)
            vec![ValType::I64], // Returns file_content string
            UserData::new(()),
            read_cache_file_cb,
        );

        // --- Register Host Function: write_cache_file ---
        let write_cache_file = Function::new(
            "write_cache_file",
            vec![ValType::I64, ValType::I64], // (filename, file_content)
            vec![],                           // Returns nothing
            UserData::new(()),
            write_cache_file_cb,
        );

        // --- Register Host Function: host_http_get ---
        let host_http_get = Function::new(
            "host_http_get",
            vec![],             // No inputs
            vec![ValType::I64], // Returns raw quote string
            UserData::new(()),
            |current_plugin, _inputs, outputs, _user_data| {
                let handle = tokio::runtime::Handle::current();
                let fetch_result = handle.block_on(async {
                    let res = reqwest::get("https://zenquotes.io/api/random").await?;
                    res.text().await
                });

                match fetch_result {
                    Ok(text) => {
                        let memory_handle = current_plugin.memory_new(text)?;
                        outputs[0] = Val::I64(memory_handle.offset() as i64);
                    }
                    Err(e) => {
                        anyhow::bail!("Host network fetch failed: {}", e);
                    }
                }
                Ok(())
            },
        );

        // Build Manifest and inject the plugin's context name dynamically
        let mut manifest = Manifest::new([Wasm::file(wasm_path)]);
        manifest.config.insert("name".to_string(), name.to_string());

        // Link all 4 host function environments into this plugin instance
        let plugin = Plugin::new(
            manifest,
            [
                host_http_get,
                download_hf_model,
                read_cache_file,
                write_cache_file,
            ],
            false,
        )?;

        Ok(Self {
            name: name.to_string(),
            plugin: Arc::new(Mutex::new(plugin)),
        })
    }
}

#[async_trait]
impl DynamicPetal for WasmPetal {
    fn name(&self) -> &str {
        &self.name
    }

    async fn dispatch_event(&self, event_name: &str, payload: Types) -> anyhow::Result<Types> {
        // 1. Serialize your application's shared data type into payload bytes
        let json_payload = serde_json::to_vec(&payload)?;

        // 2. Clone the Arc pointer so we can move it into the background thread safely
        let plugin_clone = Arc::clone(&self.plugin);
        let event_string = event_name.to_string();

        // 3. Offload execution to Tokio's blocking worker pool.
        // This stops your main async runtime engine from halting while Wasm executes.
        let output_bytes = tokio::task::spawn_blocking(move || {
            // Acquire the mutex lock over the Extism plugin runtime instance
            let mut plugin = plugin_clone.lock().unwrap();

            // Execute the function by string name match directly!
            plugin.call::<&[u8], Vec<u8>>(&event_string, &json_payload)
        })
        .await??; // The double '?' unwraps the join error and the internal execution result

        // 4. Deserialize the returned raw bytes back into your global Enum
        let result: Types = serde_json::from_slice(&output_bytes)?;
        Ok(result)
    }
}
