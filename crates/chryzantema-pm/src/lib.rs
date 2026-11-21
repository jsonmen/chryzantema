mod bootstrap;
mod utils;
pub use bootstrap::{initialize_cli, initialize_system};
use chryzantema_config::{CONFIG_FILENAME, ChryzantemaConfig, get_config_dir};
use chryzantema_error::{ChryzantemaError, PetalError};
use chryzantema_proto::Event;
use chryzantema_proto::PetalMetadata;
use chryzantema_traits::{DynamicPetal, PetalCli};
use chryzantema_types::Types;
use chryzantema_wasm_petal::WasmPetal;
use clap::Command;
use dashmap::DashMap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};
pub(crate) use utils::fetch_wasm_petals;

const PETAL_NAME: &'static str = "chryzantema-pm";

/// Manages active petals and their background worker tasks.
pub struct PetalManager {
    pub config: ChryzantemaConfig,
    // Channels used to send events to each petal's background worker
    pub petal_senders: Arc<DashMap<String, mpsc::Sender<(Event, oneshot::Sender<Types>)>>>,
    pub petals_metadata: Arc<DashMap<String, PetalMetadata>>,
}

impl PetalManager {
    pub fn new() -> Self {
        let mut config_file = PathBuf::new();
        config_file.push(get_config_dir().unwrap());
        config_file.push(CONFIG_FILENAME);
        let settings = config::Config::builder()
            .add_source::<config::File<config::FileSourceFile, config::FileFormat>>(
                config_file.into(),
            )
            .add_source(config::Environment::with_prefix("CHRYZANTEMA"))
            .build()
            .unwrap();
        let config: ChryzantemaConfig = settings.try_deserialize().unwrap();
        config.init_public_server_config().unwrap();

        Self {
            config,
            petal_senders: Arc::new(DashMap::new()),
            petals_metadata: Arc::new(DashMap::new()),
        }
    }

    /// Registers PetalManager as a petal
    pub async fn register_pm_petal(self: Arc<Self>) {
        let (tx, mut rx) = mpsc::channel::<(Event, oneshot::Sender<Types>)>(32);
        let pm_clone = Arc::clone(&self);

        tokio::spawn(async move {
            while let Some((event, res_tx)) = rx.recv().await {
                let result = match pm_clone
                    .handle_event(&event.event_name, event.payload)
                    .await
                {
                    Ok(response) => response,
                    Err(e) => Types::Error(e.to_string()),
                };

                if let Err(_sent_val) = res_tx.send(result) {
                    tracing::warn!(
                        petal = %event.petal_name,
                        event = %event.event_name,
                        "Receiver dropped before response could be delivered."
                    );
                }
            }
        });

        self.petal_senders.insert(PETAL_NAME.to_string(), tx);
    }

    /// Registers a type-erased dynamic petal and spawns its dedicated asynchronous background task.
    pub async fn register_petal(
        &self,
        petal: Box<dyn DynamicPetal>,
    ) -> Result<(), ChryzantemaError> {
        let petal_name = petal.name().to_string();

        // 1. Fetch metadata and store it in the DashMap
        let metadata = petal.metadata().await?;
        self.petals_metadata.insert(petal_name.clone(), metadata);

        // 2. Spawn background worker
        let worker_petal: Arc<dyn DynamicPetal> = Arc::from(petal);
        let (tx, mut rx) = mpsc::channel::<(Event, oneshot::Sender<Types>)>(32);

        tokio::spawn(async move {
            while let Some((event, res_tx)) = rx.recv().await {
                let result = match worker_petal
                    .dispatch_event(&event.event_name, event.payload)
                    .await
                {
                    Ok(response) => response,
                    Err(e) => Types::Error(e.to_string()),
                };

                if let Err(_sent_val) = res_tx.send(result) {
                    tracing::warn!(
                        petal = %event.petal_name,
                        event = %event.event_name,
                        "Receiver dropped before response could be delivered."
                    );
                }
            }
        });

        self.petal_senders.insert(petal_name, tx);
        Ok(())
    }

    pub async fn handle_event(
        &self,
        event_name: &str,
        payload: Types,
    ) -> Result<Types, ChryzantemaError> {
        match event_name {
            "add" => {
                // String payloads now live inside `Types::Value(serde_json::Value::String(_))`.
                if let Types::Value(serde_json::Value::String(petal_path)) = payload {
                    let path = Path::new(&petal_path);

                    if !path.is_file() {
                        return Err(ChryzantemaError::Petal {
                            petal_name: PETAL_NAME.to_string(),
                            event_name: event_name.to_string(),
                            source: PetalError::Custom(format!("Incorrect path: {}", petal_path)),
                        });
                    }

                    let is_wasm = path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext == "wasm")
                        .unwrap_or(false);

                    if !is_wasm {
                        return Err(ChryzantemaError::Petal {
                            petal_name: PETAL_NAME.to_string(),
                            event_name: event_name.to_string(),
                            source: PetalError::Custom(format!(
                                "Incorrect file type: {}",
                                petal_path
                            )),
                        });
                    }
                    let new_petal_name = path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or("unknown")
                        .to_string();
                    let petal = WasmPetal::new(&new_petal_name, path)?;
                    self.register_petal(Box::new(petal)).await?;
                    Ok(Types::Success)
                } else {
                    Err(ChryzantemaError::Petal {
                        petal_name: PETAL_NAME.to_string(),
                        event_name: event_name.to_string(),
                        source: PetalError::incorrect_dt(
                            "Value(String)",
                            &format!("{:?}", payload),
                        ),
                    })
                }
            }
            "terminate" => {
                if let Types::Value(serde_json::Value::String(petal_name)) = payload {
                    if self.petal_senders.remove(&petal_name).is_some() {
                        self.petals_metadata.remove(&petal_name);
                        Ok(Types::Success)
                    } else {
                        Err(ChryzantemaError::Petal {
                            petal_name: PETAL_NAME.to_string(),
                            event_name: event_name.to_string(),
                            source: PetalError::Custom(format!(
                                "No petal with name `{}` exists in registry",
                                petal_name
                            )),
                        })
                    }
                } else {
                    Err(ChryzantemaError::Petal {
                        petal_name: PETAL_NAME.to_string(),
                        event_name: event_name.to_string(),
                        source: PetalError::incorrect_dt(
                            "Value(String)",
                            &format!("{:?}", payload),
                        ),
                    })
                }
            }
            "reload" => {
                if let Types::Value(serde_json::Value::String(petal_path)) = payload {
                    let path = Path::new(&petal_path);

                    if !path.is_file() {
                        return Err(ChryzantemaError::Petal {
                            petal_name: PETAL_NAME.to_string(),
                            event_name: event_name.to_string(),
                            source: PetalError::Custom(format!("Incorrect path: {}", petal_path)),
                        });
                    }

                    let is_wasm = path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext == "wasm")
                        .unwrap_or(false);

                    if !is_wasm {
                        return Err(ChryzantemaError::Petal {
                            petal_name: PETAL_NAME.to_string(),
                            event_name: event_name.to_string(),
                            source: PetalError::Custom(format!(
                                "Incorrect file type: {}",
                                petal_path
                            )),
                        });
                    }

                    let petal_name = path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or("unknown")
                        .to_string();
                    self.petal_senders.remove(&petal_name);
                    self.petals_metadata.remove(&petal_name);

                    let petal = WasmPetal::new(&petal_name, path)?;
                    self.register_petal(Box::new(petal)).await?;
                    Ok(Types::Success)
                } else {
                    Err(ChryzantemaError::Petal {
                        petal_name: PETAL_NAME.to_string(),
                        event_name: event_name.to_string(),
                        source: PetalError::incorrect_dt(
                            "Value(String)",
                            &format!("{:?}", payload),
                        ),
                    })
                }
            }
            "list" => {
                let petals: Vec<String> = self
                    .petal_senders
                    .iter()
                    .map(|entry| entry.key().clone())
                    .collect();

                let message = if petals.is_empty() {
                    "No petals currently loaded.".to_string()
                } else {
                    format!("Active petals: {}", petals.join(", "))
                };
                Ok(Types::Value(serde_json::Value::String(message)))
            }
            "metadata" => {
                if let Types::Value(serde_json::Value::String(petal_name)) = payload {
                    if let Some(meta) = self.petals_metadata.get(&petal_name) {
                        match serde_json::to_value(&*meta) {
                            Ok(val) => Ok(Types::Value(val)),
                            Err(e) => Err(ChryzantemaError::serialization(
                                &*meta,
                                &PETAL_NAME,
                                event_name,
                                e,
                            )),
                        }
                    } else {
                        Err(ChryzantemaError::Petal {
                            petal_name: PETAL_NAME.to_string(),
                            event_name: event_name.to_string(),
                            source: PetalError::Custom(format!(
                                "No metadata found for petal: {}",
                                petal_name
                            )),
                        })
                    }
                } else {
                    Err(ChryzantemaError::Petal {
                        petal_name: PETAL_NAME.to_string(),
                        event_name: event_name.to_string(),
                        source: PetalError::incorrect_dt(
                            "Value(String)",
                            &format!("{:?}", payload),
                        ),
                    })
                }
            }
            "list_tools_full" => {
                let mut all_tools: Vec<serde_json::Value> = Vec::new();

                for entry in self.petals_metadata.iter() {
                    let petal_name = entry.key();
                    let metadata = entry.value();

                    for tool_def in metadata.get_all_tool_definitions(petal_name) {
                        match serde_json::to_value(&tool_def) {
                            Ok(val) => all_tools.push(val),
                            Err(e) => {
                                return Err(ChryzantemaError::serialization(
                                    &tool_def,
                                    &PETAL_NAME,
                                    event_name,
                                    e,
                                ));
                            }
                        }
                    }
                }

                Ok(Types::Value(serde_json::Value::Array(all_tools)))
            }
            "get_tool" => {
                if let Types::Value(serde_json::Value::String(tool_query)) = payload {
                    let parts: Vec<&str> = tool_query.splitn(2, "::").collect();

                    if parts.len() == 2 {
                        let petal_name = parts[0];
                        let tool_name = parts[1];

                        if let Some(meta) = self.petals_metadata.get(petal_name) {
                            if let Some(tool_info) = meta.events.get(tool_name) {
                                match serde_json::to_value(tool_info) {
                                    Ok(val) => Ok(Types::Value(val)),
                                    Err(e) => Err(ChryzantemaError::serialization(
                                        tool_info, petal_name, event_name, e,
                                    )),
                                }
                            } else {
                                Err(ChryzantemaError::Petal {
                                    petal_name: petal_name.to_string(),
                                    event_name: event_name.to_string(),
                                    source: PetalError::Custom(format!(
                                        "Tool '{}' not found in petal '{}'",
                                        tool_name, petal_name
                                    )),
                                })
                            }
                        } else {
                            Err(ChryzantemaError::Petal {
                                petal_name: petal_name.to_string(),
                                event_name: event_name.to_string(),
                                source: PetalError::Custom(format!(
                                    "Petal '{}' not found",
                                    petal_name
                                )),
                            })
                        }
                    } else {
                        Err(ChryzantemaError::Petal {
                            petal_name: "chryzantema-pm".to_string(),
                            event_name: event_name.to_string(),
                            source: PetalError::Custom(
                                "Invalid tool query format. Expected 'petal_name::tool_name'"
                                    .to_string(),
                            ),
                        })
                    }
                } else {
                    Err(ChryzantemaError::Petal {
                        petal_name: "chryzantema-pm".to_string(),
                        event_name: event_name.to_string(),
                        source: PetalError::incorrect_dt(
                            "Value(String)",
                            &format!("{:?}", payload),
                        ),
                    })
                }
            }
            _ => Err(ChryzantemaError::Petal {
                petal_name: "Manager".to_string(),
                event_name: event_name.to_string(),
                source: PetalError::Custom(format!("Unknown PetalManager event: {}", event_name)),
            }),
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
        let petal = self
            .handlers
            .get(name)
            .ok_or_else(|| anyhow::anyhow!("Petal '{}' not found", name))?;

        petal
            .handle_matches(matches)
            .ok_or_else(|| anyhow::anyhow!("Invalid arguments for petal '{}'", name))
    }
}
