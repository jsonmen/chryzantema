mod bootstrap;

pub use bootstrap::{initialize_cli, initialize_system};
use chryzantema_sdk::{EventKind, Petal, PetalCli, Types, PetalKind};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, mpsc, oneshot};
use clap::Command;

/// Manages active petals and their background worker tasks.
#[derive(Default)]
pub struct PetalManager {
    // Channels used to send events to each petal's background worker
    pub petal_senders: HashMap<String, mpsc::Sender<(EventKind, oneshot::Sender<Types>)>>,
    pub petal_kind: HashMap<String, PetalKind>,
}
impl PetalManager {
    /// Registers a petal and spawns a dedicated background task for it.
    /// This keeps the server core responsive while petals perform heavy work.
    pub fn register_petal<T: Petal + 'static>(&mut self, petal_name: &str, petal: T) {
        self.petal_kind.insert(petal_name.to_string(), petal.kind());
        let petal_arc: Arc<Mutex<dyn Petal>> = Arc::new(Mutex::new(petal));

        let petal_for_worker = Arc::clone(&petal_arc);
        // Create a buffer of 32 messages to handle spikes in demand
        let (tx, mut rx) = mpsc::channel::<(EventKind, oneshot::Sender<Types>)>(32);

        // Spawn a background worker loop for this specific petal
        tokio::spawn(async move {
            while let Some((event, res_tx)) = rx.recv().await {
                let mut petal_lock = petal_for_worker.lock().await;

                // Execute the petal logic and catch any internal errors
                let response = match petal_lock.handle_event(event).await {
                    Ok(result) => result,
                    Err(e) => Types::ErrorMessage(format!("Petal error: {}", e)),
                };

                // Return the response back to the socket handler via oneshot channel
                let _ = res_tx.send(response);
            }
        });

        self.petal_senders.insert(petal_name.to_string(), tx);
    }
}

/// Manages CLI command definitions for registered petals.
#[derive(Default)]
pub struct PetalCliManager {
    handlers: HashMap<String, Box<dyn PetalCli>>,
}

impl PetalCliManager {
    /// Maps a petal name to its CLI implementation.
    /// This allows the main CLI to dynamically build subcommands.
    pub(crate) fn register_petal<T: PetalCli + 'static>(&mut self, petal_name: &str, handler: T) {
        self.handlers
            .insert(petal_name.to_string(), Box::new(handler));
    }
    pub fn add_subcommands(&self, main_command: Command) -> Command {
        let mut cmd = main_command.subcommand(clap::Command::new("serve").about("Start the chryzantema core"));

        for handler in self.handlers.values() {
            cmd = cmd.subcommand(handler.build_command());
        }
        cmd
    }
    pub fn get_petal_event(&self, name: &str, matches: &clap::ArgMatches) -> anyhow::Result<EventKind> {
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
