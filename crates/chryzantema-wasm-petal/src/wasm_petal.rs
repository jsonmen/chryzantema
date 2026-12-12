use crate::host_functions::{
    HostContext, delete_cache_file_cb, delete_file_cb, download_file_cb, download_hf_model_cb,
    execute_bash_cb, http_get_cb, http_send_cb, read_cache_file_cb, read_file_cb,
    request_approval_cb, stream_flush_cb, stream_init_cb, stream_send_cb, write_cache_file_cb,
    write_file_cb,
};
use async_trait::async_trait;
use chryzantema_config::public_server_config;
use chryzantema_error::ChryzantemaError;
use chryzantema_proto::{PetalConfig, PetalMetadata, ResolvedConfig};
use chryzantema_sem::SpecialEventManager;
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
    host_ctx: HostContext,
}

impl WasmPetal {
    fn host_functions(ctx: UserData<HostContext>) -> Vec<Function> {
        vec![
            // Cache file ops
            Function::new(
                "read_cache_file",
                vec![ValType::I64],
                vec![ValType::I64],
                ctx.clone(),
                read_cache_file_cb,
            ),
            Function::new(
                "write_cache_file",
                vec![ValType::I64, ValType::I64],
                vec![ValType::I64],
                ctx.clone(),
                write_cache_file_cb,
            ),
            Function::new(
                "delete_cache_file",
                vec![ValType::I64],
                vec![],
                ctx.clone(),
                delete_cache_file_cb,
            ),
            // General scoped file ops: (allowed_root, rel_or_subpath[, content])
            Function::new(
                "read_file",
                vec![ValType::I64, ValType::I64],
                vec![ValType::I64],
                ctx.clone(),
                read_file_cb,
            ),
            Function::new(
                "write_file",
                vec![ValType::I64, ValType::I64, ValType::I64],
                vec![ValType::I64],
                ctx.clone(),
                write_file_cb,
            ),
            Function::new(
                "delete_file",
                vec![ValType::I64, ValType::I64],
                vec![],
                ctx.clone(),
                delete_file_cb,
            ),
            // Downloads
            Function::new(
                "download_hf_model",
                vec![ValType::I64, ValType::I64],
                vec![ValType::I64],
                ctx.clone(),
                download_hf_model_cb,
            ),
            // (url, allowed_root, dest_path, overwrite_bool_i32) -> path
            Function::new(
                "download_file",
                vec![ValType::I64, ValType::I64, ValType::I64, ValType::I32],
                vec![ValType::I64],
                ctx.clone(),
                download_file_cb,
            ),
            // HTTP
            Function::new(
                "http_get",
                vec![ValType::I64],
                vec![ValType::I64],
                ctx.clone(),
                http_get_cb,
            ),
            // (method, url, headers_json_or_empty, body_or_empty) -> json { status, body }
            Function::new(
                "http_send",
                vec![ValType::I64, ValType::I64, ValType::I64, ValType::I64],
                vec![ValType::I64],
                ctx.clone(),
                http_send_cb,
            ),
            // Execution: (command, optional_working_dir_or_empty) -> json { exit_code, stdout, stderr }
            Function::new(
                "execute_bash",
                vec![ValType::I64, ValType::I64],
                vec![ValType::I64],
                ctx.clone(),
                execute_bash_cb,
            ),
            // Approval: (message) -> approved_bool_i32 (1 = yes, 0 = no)
            Function::new(
                "request_approval",
                vec![ValType::I64],
                vec![ValType::I64],
                ctx.clone(),
                request_approval_cb,
            ),
            // Streaming:
            // stream_init() -> stream_id (u64)
            Function::new(
                "stream_init",
                vec![],
                vec![ValType::I64],
                ctx.clone(),
                stream_init_cb,
            ),
            // stream_send(stream_id: u64, json_types_value: String) -> ()
            Function::new(
                "stream_send",
                vec![ValType::I64, ValType::I64],
                vec![],
                ctx.clone(),
                stream_send_cb,
            ),
            // stream_flush(stream_id: u64) -> ()
            Function::new(
                "stream_flush",
                vec![ValType::I64],
                vec![],
                ctx,
                stream_flush_cb,
            ),
        ]
    }

    fn build_compiled_plugin<P: AsRef<Path>>(
        wasm_path: P,
        name: &str,
        extra_config: BTreeMap<String, String>,
        ctx: UserData<HostContext>,
    ) -> Result<CompiledPlugin, ChryzantemaError> {
        let mut manifest = Manifest::new([Wasm::file(wasm_path)]);
        manifest.config.insert("name".to_string(), name.to_string());

        for (k, v) in extra_config {
            manifest.config.insert(k, v);
        }

        PluginBuilder::new(manifest)
            .with_wasi(true)
            .with_functions(Self::host_functions(ctx))
            .compile()
            .map_err(|e| ChryzantemaError::wasm_petal_creation(name, e))
    }

    pub fn new<P: AsRef<Path>>(name: &str, wasm_path: P) -> Result<Self, ChryzantemaError> {
        let max_concurrent = public_server_config()
            .map(|cfg| cfg.max_concurrent_wasm_plugins)
            .ok_or(ChryzantemaError::custom(
                "Public Server Config isn't initialized",
            ))?;

        Self::with_max_concurrency(name, wasm_path, max_concurrent)
    }

    pub fn with_max_concurrency<P: AsRef<Path>>(
        name: &str,
        wasm_path: P,
        max_concurrent_plugins: usize,
    ) -> Result<Self, ChryzantemaError> {
        let permits = max_concurrent_plugins.max(1);
        let path = wasm_path.as_ref();
        let host_ctx = HostContext::default();
        let compiled = Self::build_compiled_plugin(
            path,
            name,
            BTreeMap::new(),
            UserData::new(host_ctx.clone()),
        )?;

        Ok(Self {
            name: name.to_string(),
            wasm_path: path.to_path_buf(),
            compiled: Arc::new(Mutex::new(compiled)),
            concurrency_limit: Arc::new(Semaphore::new(permits)),
            host_ctx,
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

        // Capture the task_local SpecialEventManager while still on the async task.
        let event_manager = SpecialEventManager::current().ok();
        let runtime_handle = tokio::runtime::Handle::current();

        let compiled = Arc::clone(&self.compiled);
        let host_ctx = self.host_ctx.clone();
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

            // Bind event_manager and runtime_handle into the shared HostContext
            // referenced by UserData<HostContext> inside the registered host functions.
            let _invocation_guard = host_ctx.bind_invocation(event_manager, runtime_handle);

            let result = f(&mut plugin);

            // Flush any remaining streams if the plugin didn't explicitly flush before exiting.
            host_ctx.flush_all_streams();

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
        let ctx_user_data = UserData::new(self.host_ctx.clone());

        let new_compiled = tokio::task::spawn_blocking(move || {
            Self::build_compiled_plugin(wasm_path, &name, wasm_config, ctx_user_data)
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
