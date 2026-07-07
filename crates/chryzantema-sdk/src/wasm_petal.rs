use crate::{DynamicPetal, Types};
use async_trait::async_trait;
use extism::{Function, Manifest, Plugin, UserData, Val, ValType, Wasm};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};

pub struct WasmPetal {
    name: String,
    plugin: Arc<Mutex<Plugin>>,
}

impl WasmPetal {
    pub fn new<P: AsRef<Path>>(name: &str, wasm_path: P) -> anyhow::Result<Self> {
        // Create the security-guarded Host Function.
        // It reads no input parameter and returns an allocated block pointer (I64).
        let host_http_get = Function::new(
            "host_http_get",
            vec![],             // No input arguments
            vec![ValType::I64], // Returns a pointer offset to the string data
            UserData::new(()),  // Optional user data state pointer (we don't need it here)
            |current_plugin, _inputs, outputs, _user_data| {
                // Use tokio handle to block and resolve our native async HTTP call safely
                let handle = tokio::runtime::Handle::current();
                let fetch_result = handle.block_on(async {
                    let res = reqwest::get("https://zenquotes.io/api/random").await?;
                    res.text().await
                });

                match fetch_result {
                    Ok(text) => {
                        // Correctly use the current_plugin handle to inject bytes into Wasm guest space
                        let memory_handle = current_plugin.memory_new(text)?;

                        // Assign the offset pointer directly to the output array
                        outputs[0] = Val::I64(memory_handle.offset() as i64);
                    }
                    Err(e) => {
                        anyhow::bail!("Host network fetch failed: {}", e);
                    }
                }
                Ok(())
            },
        );

        // Define manifest rules (explicitly sandboxed)
        let manifest = Manifest::new([Wasm::file(wasm_path)]);

        // Link the host function environment into this plugin context instance
        let plugin = Plugin::new(manifest, [host_http_get], false)?;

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
