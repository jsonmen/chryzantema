mod bootstrap;

pub use bootstrap::{initialize_cli, initialize_system};
use chryzantema_sdk::{Event, PetalCli, PetalStruct, Types};
use clap::Command;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, mpsc, oneshot};

/// Manages active petals and their background worker tasks.
#[derive(Default)]
pub struct PetalManager {
    // Channels used to send events to each petal's background worker
    pub petal_senders: HashMap<String, mpsc::Sender<(Event, oneshot::Sender<Types>)>>,
}
impl PetalManager {
    /// Registers a PetalStruct and spawns its dedicated asynchronous background task.
    pub fn register_petal<Ctx>(&mut self, petal: PetalStruct<Ctx>)
    where
        Ctx: Send + Sync + 'static, // Ensure context can safely traverse tokio threads
    {
        let petal_name = petal.petal_name.clone();

        // 2. Wrap the petal in an Arc so the background worker task owns a shared reference
        let petal_arc = Arc::new(petal);
        let worker_petal = Arc::clone(&petal_arc);

        // 3. Create the multi-producer, single-consumer routing channel
        let (tx, mut rx) = mpsc::channel::<(Event, oneshot::Sender<Types>)>(32);

        // 4. Spawn the background message parsing loop
        tokio::spawn(async move {
            while let Some((event, res_tx)) = rx.recv().await {
                // Fetch the registered closure using the incoming event_name string
                let response = match worker_petal.events.get(&event.event_name) {
                    Some(handler) => {
                        // Invoke the standard library Box::pin closure, passing the context pointer
                        match handler(event.payload, &worker_petal.context).await {
                            Ok(result) => result,
                            Err(e) => Types::ErrorMessage(format!("Execution failed: {}", e)),
                        }
                    }
                    None => Types::ErrorMessage(format!(
                        "Error: Event '{}' not found on petal '{}'",
                        event.event_name, worker_petal.petal_name
                    )),
                };

                // Push the response payload back to the open Unix Socket handler task
                let _ = res_tx.send(response);
            }
        });

        // 5. Store the sender handle so core/lib.rs can dispatch incoming socket streams here
        self.petal_senders.insert(petal_name, tx);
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
        let mut cmd = main_command
            .subcommand(clap::Command::new("serve").about("Start the chryzantema core"));

        for handler in self.handlers.values() {
            cmd = cmd.subcommand(handler.build_command());
        }
        cmd
    }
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
