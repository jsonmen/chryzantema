use crate::host_functions::{
    download_hf_model_cb, http_request_cb, read_cache_file_cb, write_cache_file_cb,
};
use async_trait::async_trait;
use chryzantema_proto::{PetalConfig, PetalMetadata, ResolvedConfig};
use chryzantema_traits::DynamicPetal;
use chryzantema_types::Types;
use extism::{Function, Manifest, Plugin, UserData, Val, ValType, Wasm};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub struct WasmPetal {
    name: String,
    wasm_path: PathBuf,
    petal: Arc<Mutex<Plugin>>,
}

impl WasmPetal {
    // Helper function to build the fully-featured plugin with extra configurations
    fn host_functions() -> Vec<Function> {
        let mut functions = Vec::with_capacity(5);

        let download_hf_model = Function::new(
            "download_hf_model",
            vec![ValType::I64, ValType::I64],
            vec![ValType::I64],
            UserData::new(()),
            download_hf_model_cb,
        );
        functions.push(download_hf_model);

        let read_cache_file = Function::new(
            "read_cache_file",
            vec![ValType::I64],
            vec![ValType::I64],
            UserData::new(()),
            read_cache_file_cb,
        );
        functions.push(read_cache_file);

        let write_cache_file = Function::new(
            "write_cache_file",
            vec![ValType::I64, ValType::I64],
            vec![],
            UserData::new(()),
            write_cache_file_cb,
        );
        functions.push(write_cache_file);

        let http_request = Function::new(
            "http_request",
            vec![ValType::I64],
            vec![ValType::I64],
            UserData::new(()),
            http_request_cb,
        );
        functions.push(http_request);

        let host_http_get = Function::new(
            "host_http_get",
            vec![],
            vec![ValType::I64],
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
        functions.push(host_http_get);

        functions
    }
    fn build_fully_initialized_plugin<P: AsRef<Path>>(
        wasm_path: P,
        name: &str,
        extra_config: BTreeMap<String, String>,
    ) -> anyhow::Result<Plugin> {
        let mut manifest = Manifest::new([Wasm::file(wasm_path)]);
        manifest.config.insert("name".to_string(), name.to_string());

        // Merge user-provided or resolved configurations
        for (k, v) in extra_config {
            manifest.config.insert(k, v);
        }
        let host_funcs = Self::host_functions();

        Plugin::new(manifest, host_funcs, false)
    }

    pub fn new<P: AsRef<Path>>(name: &str, wasm_path: P) -> anyhow::Result<Self> {
        // Minimal initialization to preserve resources initially
        let mut manifest = Manifest::new([Wasm::file(&wasm_path)]);
        manifest.config.insert("name".to_string(), name.to_string());

        let host_funcs = Self::host_functions();
        let plugin = Plugin::new(manifest, host_funcs, false)?;

        Ok(Self {
            name: name.to_string(),
            wasm_path: wasm_path.as_ref().to_path_buf(),
            petal: Arc::new(Mutex::new(plugin)),
        })
    }
}

#[async_trait]
impl DynamicPetal for WasmPetal {
    fn name(&self) -> &str {
        &self.name
    }

    async fn dispatch_event(&self, event_name: &str, payload: Types) -> anyhow::Result<Types> {
        let json_payload = serde_json::to_vec(&payload)?;
        let plugin_clone = Arc::clone(&self.petal);
        let event_string = event_name.to_string();

        let output_bytes = tokio::task::spawn_blocking(move || {
            let mut plugin = plugin_clone.lock().unwrap();
            plugin.call::<&[u8], Vec<u8>>(&event_string, &json_payload)
        })
        .await??;

        let result: Types = serde_json::from_slice(&output_bytes)?;
        Ok(result)
    }

    async fn metadata(&self) -> PetalMetadata {
        let plugin_clone = Arc::clone(&self.petal);
        let metadata_bytes = tokio::task::spawn_blocking(move || {
            let mut plugin = plugin_clone.lock().unwrap();
            plugin.call::<&[u8], Vec<u8>>("metadata", &[])
        })
        .await
        .unwrap()
        .unwrap();

        serde_json::from_slice(&metadata_bytes).expect("Failed to parse metadata")
    }

    async fn config(&self) -> Option<PetalConfig> {
        let plugin_clone = Arc::clone(&self.petal);

        let bytes = tokio::task::spawn_blocking(move || {
            plugin_clone
                .lock()
                .unwrap()
                .call::<&[u8], Vec<u8>>("config", &[])
                .ok()
        })
        .await
        .ok()
        .flatten()?;

        serde_json::from_slice(&bytes).ok()
    }

    async fn apply_config(&mut self, config: Option<ResolvedConfig>) -> anyhow::Result<()> {
        let wasm_config = match config {
            Some(conf) => conf.to_wasm_config(),
            None => BTreeMap::new(),
        };

        let wasm_path = self.wasm_path.clone();
        let name = self.name.clone();

        // Fully initialize the plugin with host functions and the merged configuration
        let new_plugin = tokio::task::spawn_blocking(move || {
            Self::build_fully_initialized_plugin(wasm_path, &name, wasm_config)
        })
        .await??;

        // Swap the lightweight instance with the fully-loaded one
        let mut plugin_lock = self.petal.lock().unwrap();
        *plugin_lock = new_plugin;

        Ok(())
    }
}
