use crate::host_functions::{
    download_hf_model_cb, http_request_cb, read_cache_file_cb, write_cache_file_cb,
};
use async_trait::async_trait;
use chryzantema_config::{DEFAULT_MAX_CONCURRENT_PLUGINS, public_server_config};
use chryzantema_error::ChryzantemaError;
use chryzantema_proto::{PetalConfig, PetalMetadata, ResolvedConfig};
use chryzantema_traits::DynamicPetal;
use chryzantema_types::Types;
use extism::{CompiledPlugin, Function, Manifest, Plugin, PluginBuilder, UserData, ValType, Wasm};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::Semaphore;

pub struct WasmPetal {
    name: String,
    wasm_path: PathBuf,
    compiled: Arc<Mutex<CompiledPlugin>>,
    concurrency_limit: Arc<Semaphore>,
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

    fn build_compiled_plugin<P: AsRef<Path>>(
        wasm_path: P,
        name: &str,
        extra_config: BTreeMap<String, String>,
    ) -> Result<CompiledPlugin, ChryzantemaError> {
        let mut manifest = Manifest::new([Wasm::file(wasm_path)]);
        manifest.config.insert("name".to_string(), name.to_string());

        for (k, v) in extra_config {
            manifest.config.insert(k, v);
        }

        PluginBuilder::new(manifest)
            .with_wasi(true)
            .with_functions(Self::host_functions())
            .compile()
            .map_err(|e| ChryzantemaError::wasm_petal_creation(name, e))
    }

    pub fn new<P: AsRef<Path>>(name: &str, wasm_path: P) -> Result<Self, ChryzantemaError> {
        let max_concurrent = public_server_config()
            .map(|cfg| cfg.max_concurrent_plugins)
            .unwrap_or(DEFAULT_MAX_CONCURRENT_PLUGINS);

        Self::with_max_concurrency(name, wasm_path, max_concurrent)
    }

    pub fn with_max_concurrency<P: AsRef<Path>>(
        name: &str,
        wasm_path: P,
        max_concurrent_plugins: usize,
    ) -> Result<Self, ChryzantemaError> {
        let permits = max_concurrent_plugins.max(1);
        let path = wasm_path.as_ref();
        let compiled = Self::build_compiled_plugin(path, name, BTreeMap::new())?;

        Ok(Self {
            name: name.to_string(),
            wasm_path: path.to_path_buf(),
            compiled: Arc::new(Mutex::new(compiled)),
            concurrency_limit: Arc::new(Semaphore::new(permits)),
        })
    }

    async fn run_with_plugin<F, T>(&self, op_name: &str, f: F) -> Result<T, ChryzantemaError>
    where
        F: FnOnce(&mut Plugin) -> Result<T, ChryzantemaError> + Send + 'static,
        T: Send + 'static,
    {
        let _permit = self
            .concurrency_limit
            .acquire()
            .await
            .map_err(|_| ChryzantemaError::mutex_poisoned(&self.name))?;

        let compiled = Arc::clone(&self.compiled);
        let petal_name = self.name.clone();
        let op_string = op_name.to_string();

        tokio::task::spawn_blocking(move || {
            let mut plugin = {
                let compiled_guard = compiled
                    .lock()
                    .map_err(|_| ChryzantemaError::mutex_poisoned(&petal_name))?;
                Plugin::new_from_compiled(&compiled_guard)
                    .map_err(|e| ChryzantemaError::wasm_petal_creation(&petal_name, e))?
            };

            let result = f(&mut plugin);
            drop(plugin);
            result
        })
        .await
        .map_err(|e| ChryzantemaError::TaskJoinFailed {
            petal_name: self.name.clone(),
            event_name: op_string,
            source: e,
        })?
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

        let event_string = event_name.to_string();
        let petal_name = self.name.clone();

        let output_bytes = self
            .run_with_plugin(event_name, move |plugin| {
                plugin
                    .call::<&[u8], Vec<u8>>(&event_string, &json_payload)
                    .map_err(|e| ChryzantemaError::extism_execution(&petal_name, &event_string, e))
            })
            .await?;

        serde_json::from_slice(&output_bytes).map_err(|e| {
            ChryzantemaError::deserialization(
                &String::from_utf8_lossy(&output_bytes),
                &self.name,
                event_name,
                e,
            )
        })
    }

    async fn metadata(&self) -> Result<PetalMetadata, ChryzantemaError> {
        let petal_name = self.name.clone();

        let metadata_bytes = self
            .run_with_plugin("metadata", move |plugin| {
                plugin
                    .call::<&[u8], Vec<u8>>("metadata", &[])
                    .map_err(|e| ChryzantemaError::extism_execution(&petal_name, "metadata", e))
            })
            .await?;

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
        let petal_name = self.name.clone();

        let bytes = self
            .run_with_plugin("config", move |plugin| {
                if !plugin.function_exists("config") {
                    return Ok(None);
                }

                plugin
                    .call::<&[u8], Vec<u8>>("config", &[])
                    .map(Some)
                    .map_err(|e| ChryzantemaError::extism_execution(&petal_name, "config", e))
            })
            .await?;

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

        let new_compiled = tokio::task::spawn_blocking(move || {
            Self::build_compiled_plugin(wasm_path, &name, wasm_config)
        })
        .await
        .map_err(|e| ChryzantemaError::TaskJoinFailed {
            petal_name: self.name.clone(),
            event_name: "apply_config".to_string(),
            source: e,
        })??;

        let mut compiled_guard = self
            .compiled
            .lock()
            .map_err(|_| ChryzantemaError::mutex_poisoned(&self.name))?;
        *compiled_guard = new_compiled;

        Ok(())
    }
}
