mod bootstrap;
mod utils;
pub use bootstrap::{initialize_cli, initialize_system};
use chryzantema_config::Settings;
use chryzantema_proto::Event;
use chryzantema_traits::{DynamicPetal, PetalCli};
use chryzantema_types::Types;
use chryzantema_wasm_petal::WasmPetal;
use clap::Command;
use dashmap::DashMap;
use std::collections::HashMap;
pub use std::path::Path;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};
pub(crate) use utils::fetch_wasm_petals;

/// Manages active petals and their background worker tasks.
#[derive(Default)]
pub struct PetalManager {
    pub config: Settings,
    // Channels used to send events to each petal's background worker
    pub petal_senders: Arc<DashMap<String, mpsc::Sender<(Event, oneshot::Sender<Types>)>>>,
}

impl PetalManager {
    /// Registers PetalManager as a petal
    pub async fn register_pm_petal(self: Arc<Self>) {
        let (tx, mut rx) = mpsc::channel::<(Event, oneshot::Sender<Types>)>(32);
        let pm_clone = Arc::clone(&self);

        tokio::spawn(async move {
            while let Some((event, res_tx)) = rx.recv().await {
                let response = pm_clone
                    .handle_event(&event.event_name, event.payload)
                    .await;
                let _ = res_tx.send(response);
            }
        });

        self.petal_senders.insert("chryzantema-pm".to_string(), tx);
    }
    /// Registers a type-erased dynamic petal and spawns its dedicated asynchronous background task.
    pub async fn register_petal(&self, petal: Box<dyn DynamicPetal>) {
        let petal_name = petal.name().to_string();
        let worker_petal: Arc<dyn DynamicPetal> = Arc::from(petal);
        let (tx, mut rx) = mpsc::channel::<(Event, oneshot::Sender<Types>)>(32);

        tokio::spawn(async move {
            while let Some((event, res_tx)) = rx.recv().await {
                let response = match worker_petal
                    .dispatch_event(&event.event_name, event.payload)
                    .await
                {
                    Ok(result) => result,
                    Err(e) => Types::ErrorMessage(format!("Execution failed: {}", e)),
                };
                let _ = res_tx.send(response);
            }
        });

        self.petal_senders.insert(petal_name, tx);
    }

    pub async fn handle_event(&self, event_name: &str, payload: Types) -> Types {
        match event_name {
            "add" => {
                if let Types::Message(petal_path) = payload {
                    let path = Path::new(&petal_path);
                    if !path.is_file() {
                        return Types::ErrorMessage(format!("Incorrect path: {}", petal_path));
                    }

                    let is_wasm = path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext == "wasm")
                        .unwrap_or(false);

                    if !is_wasm {
                        return Types::ErrorMessage(format!("Incorrect file type: {}", petal_path));
                    }

                    let petal_name = path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or("InvalidFileName")
                        .to_string();

                    if let Ok(petal) = WasmPetal::new(&petal_name, path) {
                        self.register_petal(Box::new(petal)).await;
                        Types::Success
                    } else {
                        Types::ErrorMessage(String::from("Petal creation error"))
                    }
                } else {
                    Types::ErrorMessage(String::from("Incorrect datatype received"))
                }
            }
            "terminate" => {
                if let Types::Message(petal_name) = payload {
                    if self.petal_senders.remove(&petal_name).is_some() {
                        Types::Success
                    } else {
                        Types::ErrorMessage(format!(
                            "No petal with name `{}` exists in registry",
                            petal_name
                        ))
                    }
                } else {
                    Types::ErrorMessage(String::from("Incorrect datatype received"))
                }
            }
            "reload" => {
                // User provides the path to the new/updated .wasm file
                if let Types::Message(petal_path) = payload {
                    let path = Path::new(&petal_path);
                    if !path.is_file() {
                        return Types::ErrorMessage(format!("Incorrect path: {}", petal_path));
                    }

                    let is_wasm = path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext == "wasm")
                        .unwrap_or(false);

                    if !is_wasm {
                        return Types::ErrorMessage(format!("Incorrect file type: {}", petal_path));
                    }

                    // Derive the petal name from the filename (e.g., "my_plugin.wasm" -> "my_plugin")
                    let petal_name = path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or("InvalidFileName")
                        .to_string();

                    // 1. Terminate the existing petal if it exists.
                    // Removing it from DashMap drops the mpsc::Sender, instantly killing the old background task.
                    self.petal_senders.remove(&petal_name);

                    // 2. Load and register the new petal from the provided path
                    if let Ok(petal) = WasmPetal::new(&petal_name, path) {
                        self.register_petal(Box::new(petal)).await;
                        Types::Success
                    } else {
                        Types::ErrorMessage(String::from("Petal creation error"))
                    }
                } else {
                    Types::ErrorMessage(String::from("Incorrect datatype received"))
                }
            }
            "list" => {
                let petals: Vec<String> = self
                    .petal_senders
                    .iter()
                    .map(|entry| entry.key().clone())
                    .collect();

                if petals.is_empty() {
                    Types::Message("No petals currently loaded.".to_string())
                } else {
                    Types::Message(format!("Active petals: {}", petals.join(", ")))
                }
            }
            _ => Types::ErrorMessage(format!("Unknown PetalManager event: {}", event_name)),
        }
    }
}

/// Manages CLI command definitions for registered petals.
#[derive(Default)]
pub struct PetalCliManager {
    handlers: HashMap<String, Box<dyn PetalCli>>,
}

impl PetalCliManager {
    /// Maps a petal name to its pre-boxed CLI implementation.
    /// This allows the initialization block to feed trait objects directly from the distributed slice.
    pub fn register_petal(&mut self, petal_name: &str, handler: Box<dyn PetalCli>) {
        self.handlers.insert(petal_name.to_string(), handler);
    }

    /// Dynamically binds every discovered plugin's custom subcommands to the primary application interface.
    pub fn add_subcommands(&self, main_command: Command) -> Command {
        let mut cmd = main_command
            .subcommand(clap::Command::new("serve").about("Start the chryzantema core"));

        for handler in self.handlers.values() {
            cmd = cmd.subcommand(handler.build_command());
        }
        cmd
    }

    /// Matches the incoming CLI terminal parameters to the targeted plugin, returning an execution event payload.
    pub fn get_petal_event(&self, name: &str, matches: &clap::ArgMatches) -> anyhow::Result<Event> {
        // Find petal CLI handler by petal name
        let petal = self
            .handlers
            .get(name)
            .ok_or_else(|| anyhow::anyhow!("Petal '{}' not found", name))?;

        // Convert CLI arguments into a system Event
        petal
            .handle_matches(matches)
            .ok_or_else(|| anyhow::anyhow!("Invalid arguments for petal '{}'", name))
    }
}
