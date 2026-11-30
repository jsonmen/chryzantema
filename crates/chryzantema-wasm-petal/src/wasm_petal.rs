use crate::host_functions::{
    download_hf_model_cb, http_request_cb, read_cache_file_cb, write_cache_file_cb,
};
use async_trait::async_trait;
use chryzantema_error::ChryzantemaError;
use chryzantema_proto::{PetalConfig, PetalMetadata, ResolvedConfig};
use chryzantema_traits::DynamicPetal;
use chryzantema_types::Types;
use extism::{Function, Manifest, Plugin, UserData, ValType, Wasm};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub struct WasmPetal {
    name: String,
    wasm_path: PathBuf,
    petal: Arc<Mutex<Plugin>>,
}

impl WasmPetal {
    fn host_functions() -> Vec<Function> {
        let mut functions = Vec::with_capacity(4);

        functions.push(Function::new(
            "download_hf_model",
            vec![ValType::I64, ValType::I64],
            vec![ValType::I64],
            UserData::new(()),
            download_hf_model_cb,
        ));

        functions.push(Function::new(
            "read_cache_file",
            vec![ValType::I64],
            vec![ValType::I64],
            UserData::new(()),
            read_cache_file_cb,
        ));

        functions.push(Function::new(
            "write_cache_file",
            vec![ValType::I64, ValType::I64],
            vec![],
            UserData::new(()),
            write_cache_file_cb,
        ));

        functions.push(Function::new(
            "http_request",
            vec![ValType::I64],
            vec![ValType::I64],
            UserData::new(()),
            http_request_cb,
        ));

        functions
    }

    fn build_fully_initialized_plugin<P: AsRef<Path>>(
        wasm_path: P,
        name: &str,
        extra_config: BTreeMap<String, String>,
    ) -> Result<Plugin, ChryzantemaError> {
        let mut manifest = Manifest::new([Wasm::file(wasm_path)]);
        manifest.config.insert("name".to_string(), name.to_string());

        for (k, v) in extra_config {
            manifest.config.insert(k, v);
        }

        let host_funcs = Self::host_functions();
        Plugin::new(manifest, host_funcs, false)
            .map_err(|e| ChryzantemaError::wasm_petal_creation(name, e))
    }

    // Changed from anyhow::Result to ChryzantemaError for consistency
    pub fn new<P: AsRef<Path>>(name: &str, wasm_path: P) -> Result<Self, ChryzantemaError> {
        let path = wasm_path.as_ref();
        let mut manifest = Manifest::new([Wasm::file(path)]);
        manifest.config.insert("name".to_string(), name.to_string());

        let host_funcs = Self::host_functions();
        let plugin = Plugin::new(manifest, host_funcs, false)
            .map_err(|e| ChryzantemaError::wasm_petal_creation(name, e))?;

        Ok(Self {
            name: name.to_string(),
            wasm_path: path.to_path_buf(),
            petal: Arc::new(Mutex::new(plugin)),
        })
    }
}

#[async_trait]
impl DynamicPetal for WasmPetal {
    fn name(&self) -> &str {
        &self.name
    }

    async fn dispatch_event(
        &self,
        event_name: &str,
        payload: Types,
    ) -> Result<Types, ChryzantemaError> {
        let json_payload = serde_json::to_vec(&payload)
            .map_err(|e| ChryzantemaError::serialization(&payload, &self.name, event_name, e))?;

        let plugin_clone = Arc::clone(&self.petal);
        let event_string = event_name.to_string();
        let petal_name = self.name.clone();

        // The ?? operator cleanly handles both the JoinError and the inner closure Result
        let output_bytes = tokio::task::spawn_blocking(move || {
            let mut plugin = plugin_clone
                .lock()
                .map_err(|_| ChryzantemaError::mutex_poisoned(&petal_name))?;

            plugin
                .call::<&[u8], Vec<u8>>(&event_string, &json_payload)
                .map_err(|e| ChryzantemaError::extism_execution(&petal_name, &event_string, e))
        })
        .await
        .map_err(|e| ChryzantemaError::TaskJoinFailed {
            petal_name: self.name.clone(),
            event_name: event_name.to_string(),
            source: e,
        })??;

        serde_json::from_slice(&output_bytes).map_err(|e| {
            ChryzantemaError::deserialization(
                &String::from_utf8_lossy(&output_bytes),
                &self.name.clone(),
                event_name,
                e,
            )
        })
    }

    async fn metadata(&self) -> Result<PetalMetadata, ChryzantemaError> {
        let plugin_clone = Arc::clone(&self.petal);
        let petal_name = self.name.clone();

        let metadata_bytes = tokio::task::spawn_blocking(move || {
            let mut plugin = plugin_clone
                .lock()
                .map_err(|_| ChryzantemaError::mutex_poisoned(&petal_name))?;

            plugin
                .call::<&[u8], Vec<u8>>("metadata", &[])
                .map_err(|e| ChryzantemaError::extism_execution(&petal_name, "metadata", e))
        })
        .await
        .map_err(|e| ChryzantemaError::TaskJoinFailed {
            petal_name: self.name.clone(),
            event_name: "metadata".to_string(),
            source: e,
        })??;

        serde_json::from_slice(&metadata_bytes).map_err(|e| {
            ChryzantemaError::deserialization(
                &String::from_utf8_lossy(&metadata_bytes),
                &self.name,
                "metadata",
                e,
            )
        })
    }

    async fn config(&self) -> Result<Option<PetalConfig>, ChryzantemaError> {
        let plugin_clone = Arc::clone(&self.petal);
        let petal_name = self.name.clone();

        let bytes = tokio::task::spawn_blocking(move || {
            let mut plugin = plugin_clone
                .lock()
                .map_err(|_| ChryzantemaError::mutex_poisoned(&petal_name))?;

            if !plugin.function_exists("config") {
                return Ok(None);
            }

            plugin
                .call::<&[u8], Vec<u8>>("config", &[])
                .map(Some)
                .map_err(|e| ChryzantemaError::extism_execution(&petal_name, "config", e))
        })
        .await
        .map_err(|e| ChryzantemaError::TaskJoinFailed {
            petal_name: self.name.clone(),
            event_name: "config".to_string(),
            source: e,
        })??;

        match bytes {
            Some(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|e| {
                ChryzantemaError::deserialization(
                    &String::from_utf8_lossy(&bytes),
                    &self.name,
                    "config",
                    e,
                )
            }),
            None => Ok(None),
        }
    }

    async fn apply_config(
        &mut self,
        config: Option<ResolvedConfig>,
    ) -> Result<(), ChryzantemaError> {
        let wasm_config = match config {
            Some(conf) => conf.to_wasm_config(),
            None => BTreeMap::new(),
        };

        let wasm_path = self.wasm_path.clone();
        let name = self.name.clone();

        let new_plugin = tokio::task::spawn_blocking(move || {
            Self::build_fully_initialized_plugin(wasm_path, &name, wasm_config)
        })
        .await
        .map_err(|e| ChryzantemaError::TaskJoinFailed {
            petal_name: self.name.clone(),
            event_name: "apply_config".to_string(),
            source: e,
        })??;

        let mut plugin_lock = self
            .petal
            .lock()
            .map_err(|_| ChryzantemaError::mutex_poisoned(&self.name))?;

        *plugin_lock = new_plugin;

        Ok(())
    }
}
