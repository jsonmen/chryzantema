mod bootstrap;
mod utils;
pub use bootstrap::{initialize_cli, initialize_system};
use chryzantema_config::Settings;
use chryzantema_proto::Event;
use chryzantema_traits::{DynamicPetal, PetalCli};
use chryzantema_types::Types;
use clap::Command;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};
pub(crate) use utils::fetch_wasm_petals;

/// Manages active petals and their background worker tasks.
#[derive(Default)]
pub struct PetalManager {
    pub config: Settings,
    // Channels used to send events to each petal's background worker
    pub petal_senders: HashMap<String, mpsc::Sender<(Event, oneshot::Sender<Types>)>>,
}

impl PetalManager {
    /// Registers a type-erased dynamic petal and spawns its dedicated asynchronous background task.
    pub fn register_petal(&mut self, petal: Box<dyn DynamicPetal>) {
        // 1. Extract the name using the trait method
        let petal_name = petal.name().to_string();

        // 2. Convert the Box into an Arc directly to share it with the Tokio task thread safely
        let worker_petal: Arc<dyn DynamicPetal> = Arc::from(petal);

        // 3. Create the multi-producer, single-consumer routing channel
        let (tx, mut rx) = mpsc::channel::<(Event, oneshot::Sender<Types>)>(32);

        // 4. Spawn the background message parsing loop
        tokio::spawn(async move {
            while let Some((event, res_tx)) = rx.recv().await {
                // 5. Direct, clean encapsulation invocation!
                // The underlying map-lookup and context-referencing happen inside the trait execution.
                let response = match worker_petal
                    .dispatch_event(&event.event_name, event.payload)
                    .await
                {
                    Ok(result) => result,
                    Err(e) => Types::ErrorMessage(format!("Execution failed: {}", e)),
                };

                // Return the response back to the socket handler via oneshot channel
                let _ = res_tx.send(response);
            }
        });

        // 6. Store the sender handle so core/lib.rs can dispatch incoming socket streams here
        self.petal_senders.insert(petal_name, tx);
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
