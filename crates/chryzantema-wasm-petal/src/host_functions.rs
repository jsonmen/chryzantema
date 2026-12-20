use chryzantema_error::PetalError;
use chryzantema_functions::{
    StreamManager, delete_cache_file, delete_file, download_file, download_hf_model, execute_bash,
    http_get, http_send, read_cache_file, read_file, request_approval, stream_init,
    write_cache_file, write_file,
};
use chryzantema_types::Types;
use extism::{CurrentPlugin, Plugin, UserData, Val};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use tokio::runtime::Handle;

static NEXT_STREAM_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct InvocationState {
    event_manager: Option<chryzantema_sem::SpecialEventManager>,
    handle: Option<Handle>,
    streams: HashMap<u64, StreamManager>,
}

#[derive(Clone, Default)]
pub struct HostContext {
    state: Arc<Mutex<InvocationState>>,
}

pub struct InvocationGuard {
    state: Arc<Mutex<InvocationState>>,
}

impl Drop for InvocationGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.streams.clear();
            guard.event_manager = None;
            guard.handle = None;
        }
    }
}

impl HostContext {
    pub fn new(
        event_manager: Option<chryzantema_sem::SpecialEventManager>,
        handle: Handle,
    ) -> Self {
        Self {
            state: Arc::new(Mutex::new(InvocationState {
                event_manager,
                handle: Some(handle),
                streams: HashMap::new(),
            })),
        }
    }

    /// Rebinds an existing `HostContext` (e.g. held inside `UserData<HostContext>`)
    /// for a new plugin invocation and returns a guard that cleans up on drop.
    pub fn bind_invocation(
        &self,
        event_manager: Option<chryzantema_sem::SpecialEventManager>,
        handle: Handle,
    ) -> InvocationGuard {
        if let Ok(mut guard) = self.state.lock() {
            guard.streams.clear();
            guard.event_manager = event_manager;
            guard.handle = Some(handle);
        }
        InvocationGuard {
            state: Arc::clone(&self.state),
        }
    }

    pub fn install_for_plugin(&self, _plugin: &mut Plugin) -> InvocationGuard {
        InvocationGuard {
            state: Arc::clone(&self.state),
        }
    }

    pub fn flush_all_streams(&self) {
        let handle_opt = self.state.lock().ok().and_then(|g| g.handle.clone());
        let streams: Vec<(u64, StreamManager)> = self
            .state
            .lock()
            .ok()
            .map(|mut g| g.streams.drain().collect())
            .unwrap_or_default();

        if let Some(handle) = handle_opt {
            for (_id, mut mgr) in streams {
                let _ = handle.block_on(mgr.flush());
            }
        }
    }

    fn handle(&self) -> Result<Handle, PetalError> {
        self.state
            .lock()
            .map_err(|_| PetalError::custom("HostContext mutex poisoned"))?
            .handle
            .clone()
            .ok_or_else(|| PetalError::custom("Tokio runtime handle not initialized for host call"))
    }

    fn event_manager(&self) -> Result<chryzantema_sem::SpecialEventManager, PetalError> {
        self.state
            .lock()
            .map_err(|_| PetalError::custom("HostContext mutex poisoned"))?
            .event_manager
            .clone()
            .ok_or_else(|| PetalError::custom("SpecialEventManager not available in this context"))
    }
}

fn plugin_name(plugin: &CurrentPlugin) -> String {
    plugin
        .manifest()
        .config
        .get("name")
        .cloned()
        .unwrap_or_else(|| plugin.id().to_string())
}

fn read_str(plugin: &mut CurrentPlugin, val: &Val, arg_name: &str) -> Result<String, PetalError> {
    plugin.memory_get_val(val).map_err(|e| {
        PetalError::Custom(format!(
            "Failed to read '{}' from Wasm memory: {}",
            arg_name, e
        ))
    })
}
fn write_str(plugin: &mut CurrentPlugin, out: &mut Val, value: String) -> Result<(), PetalError> {
    plugin
        .memory_set_val(out, value)
        .map_err(|e| PetalError::Custom(format!("Failed to write string to Wasm memory: {}", e)))
}

fn extract_host_ctx(user_data: &UserData<HostContext>) -> Result<HostContext, PetalError> {
    let guard = user_data.get().map_err(|e| {
        PetalError::Custom(format!("Failed to access UserData<HostContext>: {}", e))
    })?;
    let ctx_guard = guard
        .lock()
        .map_err(|_| PetalError::custom("UserData<HostContext> lock poisoned"))?;
    Ok(ctx_guard.clone())
}

// ============================================================================
// Cache File Callbacks
// ============================================================================

pub(crate) fn read_cache_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let filename = read_str(plugin, &inputs[0], "filename")?;
    let name = plugin_name(plugin);
    let content = handle.block_on(read_cache_file(&name, &filename))?;

    write_str(plugin, &mut outputs[0], content)?;
    Ok(())
}

pub(crate) fn write_cache_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let filename = read_str(plugin, &inputs[0], "filename")?;
    let content = read_str(plugin, &inputs[1], "content")?;
    let name = plugin_name(plugin);

    let saved_path = handle.block_on(write_cache_file(&name, &filename, &content))?;
    write_str(
        plugin,
        &mut outputs[0],
        saved_path.to_string_lossy().into_owned(),
    )?;
    Ok(())
}

pub(crate) fn delete_cache_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    _outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let filename = read_str(plugin, &inputs[0], "filename")?;
    let name = plugin_name(plugin);

    handle.block_on(delete_cache_file(&name, &filename))?;
    Ok(())
}

// ============================================================================
// General Scoped File Callbacks
// ============================================================================

pub(crate) fn read_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let allowed_root = read_str(plugin, &inputs[0], "allowed_root")?;
    let path = read_str(plugin, &inputs[1], "path")?;

    let bytes = handle.block_on(read_file(Path::new(&allowed_root), Path::new(&path)))?;
    let text = String::from_utf8(bytes)
        .map_err(|e| PetalError::Custom(format!("File content is not valid UTF-8: {}", e)))?;
    write_str(plugin, &mut outputs[0], text)?;
    Ok(())
}

pub(crate) fn write_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let allowed_root = read_str(plugin, &inputs[0], "allowed_root")?;
    let path = read_str(plugin, &inputs[1], "path")?;
    let content = read_str(plugin, &inputs[2], "content")?;

    let saved_path = handle.block_on(write_file(
        Path::new(&allowed_root),
        Path::new(&path),
        content.as_bytes(),
    ))?;
    write_str(
        plugin,
        &mut outputs[0],
        saved_path.to_string_lossy().into_owned(),
    )?;
    Ok(())
}

pub(crate) fn delete_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    _outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let allowed_root = read_str(plugin, &inputs[0], "allowed_root")?;
    let path = read_str(plugin, &inputs[1], "path")?;

    handle.block_on(delete_file(Path::new(&allowed_root), Path::new(&path)))?;
    Ok(())
}

// ============================================================================
// Download Callbacks
// ============================================================================

pub(crate) fn download_hf_model_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let repo_path = read_str(plugin, &inputs[0], "repo_path")?;
    let filename = read_str(plugin, &inputs[1], "filename")?;

    let path = handle.block_on(download_hf_model(&repo_path, &filename))?;
    write_str(plugin, &mut outputs[0], path.to_string_lossy().into_owned())?;
    Ok(())
}

pub(crate) fn download_file_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let url = read_str(plugin, &inputs[0], "url")?;
    let allowed_root = read_str(plugin, &inputs[1], "allowed_root")?;
    let dest_path = read_str(plugin, &inputs[2], "dest_path")?;
    let overwrite = inputs[3].unwrap_i32() != 0;

    let path = handle.block_on(download_file(
        &url,
        Path::new(&allowed_root),
        Path::new(&dest_path),
        overwrite,
    ))?;
    write_str(plugin, &mut outputs[0], path.to_string_lossy().into_owned())?;
    Ok(())
}

// ============================================================================
// HTTP Callbacks
// ============================================================================

#[derive(Serialize)]
struct SerializedHttpResponse {
    status: u16,
    body: String,
}

pub(crate) fn http_get_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let url = read_str(plugin, &inputs[0], "url")?;

    let body = handle.block_on(http_get(&url))?;
    write_str(plugin, &mut outputs[0], body)?;
    Ok(())
}

pub(crate) fn http_send_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let method = read_str(plugin, &inputs[0], "method")?;
    let url = read_str(plugin, &inputs[1], "url")?;
    let headers_raw = read_str(plugin, &inputs[2], "headers")?;
    let body_raw = read_str(plugin, &inputs[3], "body")?;

    let headers: Option<HashMap<String, String>> = if headers_raw.trim().is_empty() {
        None
    } else {
        Some(
            serde_json::from_str(&headers_raw)
                .map_err(|e| PetalError::Custom(format!("Invalid headers JSON: {}", e)))?,
        )
    };

    let body = if body_raw.is_empty() {
        None
    } else {
        Some(body_raw)
    };

    let resp = handle.block_on(http_send(&method, &url, headers, body))?;
    let encoded = serde_json::to_string(&SerializedHttpResponse {
        status: resp.status,
        body: resp.body,
    })
    .map_err(|e| PetalError::Custom(format!("Failed to serialize HTTP response: {}", e)))?;

    write_str(plugin, &mut outputs[0], encoded)?;
    Ok(())
}

// ============================================================================
// Bash Execution Callback
// ============================================================================

#[derive(Serialize)]
struct SerializedCommandOutput {
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
}

pub(crate) fn execute_bash_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let command = read_str(plugin, &inputs[0], "command")?;
    let working_dir_raw = read_str(plugin, &inputs[1], "working_dir")?;

    let working_dir = if working_dir_raw.trim().is_empty() {
        None
    } else {
        Some(Path::new(&working_dir_raw).to_path_buf())
    };

    let out = handle.block_on(execute_bash(&command, working_dir.as_deref()))?;
    let encoded = serde_json::to_string(&SerializedCommandOutput {
        exit_code: out.exit_code,
        stdout: out.stdout,
        stderr: out.stderr,
    })
    .map_err(|e| PetalError::Custom(format!("Failed to serialize command output: {}", e)))?;
    write_str(plugin, &mut outputs[0], encoded)?;
    Ok(())
}

// ============================================================================
// Approval & Stream Callbacks (Bridged from task_local SpecialEventManager)
// ============================================================================

pub(crate) fn request_approval_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let manager = ctx.event_manager()?;
    let message = read_str(plugin, &inputs[0], "message")?;

    let approved = handle.block_on(async move {
        chryzantema_sem::SPECIAL_EVENT_MANAGER
            .scope(manager, request_approval(message))
            .await
    })?;

    let status = if approved { "y" } else { "n" };
    write_str(plugin, &mut outputs[0], status.to_string())?;
    Ok(())
}

pub(crate) fn stream_init_cb(
    plugin: &mut CurrentPlugin,
    _inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let manager = ctx.event_manager()?;

    let stream_mgr = handle.block_on(async move {
        chryzantema_sem::SPECIAL_EVENT_MANAGER
            .scope(manager, stream_init())
            .await
    })?;

    let stream_id = NEXT_STREAM_ID.fetch_add(1, Ordering::Relaxed);
    {
        let mut guard = ctx
            .state
            .lock()
            .map_err(|_| PetalError::custom("HostContext mutex poisoned"))?;
        guard.streams.insert(stream_id, stream_mgr);
    }

    write_str(plugin, &mut outputs[0], stream_id.to_string())?;
    Ok(())
}

pub(crate) fn stream_send_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    _outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let stream_id_str = read_str(plugin, &inputs[0], "stream_id")?;
    let stream_id: u64 = stream_id_str
        .parse()
        .map_err(|e| PetalError::Custom(format!("Invalid stream_id '{}': {}", stream_id_str, e)))?;
    let payload_json = read_str(plugin, &inputs[1], "payload")?;

    let value: Types = serde_json::from_str(&payload_json).map_err(|e| {
        PetalError::Custom(format!("Failed to deserialize stream Types payload: {}", e))
    })?;

    let mut stream_mgr = {
        let mut guard = ctx
            .state
            .lock()
            .map_err(|_| PetalError::custom("HostContext mutex poisoned"))?;
        guard.streams.remove(&stream_id).ok_or_else(|| {
            PetalError::custom(format!("Unknown or closed stream_id {}", stream_id))
        })?
    };

    let send_res = handle.block_on(async move {
        let res = stream_mgr.send(value).await;
        (res, stream_mgr)
    });

    match send_res {
        (Ok(()), mgr) => {
            if let Ok(mut guard) = ctx.state.lock() {
                guard.streams.insert(stream_id, mgr);
            }
            Ok(())
        }
        (Err(e), _mgr) => Err(e.into()),
    }
}

pub(crate) fn stream_flush_cb(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    _outputs: &mut [Val],
    user_data: UserData<HostContext>,
) -> Result<(), extism::Error> {
    let ctx = extract_host_ctx(&user_data)?;
    let handle = ctx.handle()?;
    let stream_id_str = read_str(plugin, &inputs[0], "stream_id")?;
    let stream_id: u64 = stream_id_str
        .parse()
        .map_err(|e| PetalError::Custom(format!("Invalid stream_id '{}': {}", stream_id_str, e)))?;

    let mut stream_mgr = {
        let mut guard = ctx
            .state
            .lock()
            .map_err(|_| PetalError::custom("HostContext mutex poisoned"))?;
        guard.streams.remove(&stream_id).ok_or_else(|| {
            PetalError::custom(format!("Unknown or closed stream_id {}", stream_id))
        })?
    };

    let flush_res = handle.block_on(async move {
        let res = stream_mgr.flush().await;
        (res, stream_mgr)
    });

    match flush_res {
        (Ok(()), mgr) => {
            if let Ok(mut guard) = ctx.state.lock() {
                guard.streams.insert(stream_id, mgr);
            }
            Ok(())
        }
        (Err(e), _mgr) => Err(e.into()),
    }
}
