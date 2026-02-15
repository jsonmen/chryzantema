mod bootstrap;

pub use bootstrap::{initialize_cli, initialize_system};
use chryzantema_sdk::{Event, Petal, PetalCli, Types};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, mpsc, oneshot};

/// Manages active petals and their background worker tasks.
#[derive(Default)]
pub struct PetalManager {
    // Stores the thread-safe state of each petal
    pub petals: HashMap<String, Arc<Mutex<dyn Petal>>>,
    // Channels used to send events to each petal's background worker
    pub petal_senders: HashMap<String, mpsc::Sender<(Event, oneshot::Sender<Types>)>>,
}

impl PetalManager {
    /// Registers a petal and spawns a dedicated background task for it.
    /// This keeps the server core responsive while petals perform heavy work.
    pub fn register_petal<T: Petal + 'static>(&mut self, petal_name: &str, petal: T) {
        let petal_arc: Arc<Mutex<dyn Petal>> = Arc::new(Mutex::new(petal));

        let petal_for_worker = Arc::clone(&petal_arc);
        // Create a buffer of 32 messages to handle spikes in demand
        let (tx, mut rx) = mpsc::channel::<(Event, oneshot::Sender<Types>)>(32);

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

        self.petals.insert(petal_name.to_string(), petal_arc);
        self.petal_senders.insert(petal_name.to_string(), tx);
    }
}

/// Manages CLI command definitions for registered petals.
#[derive(Default)]
pub struct PetalCliManager {
    pub handlers: HashMap<String, Box<dyn PetalCli>>,
}

impl PetalCliManager {
    /// Maps a petal name to its CLI implementation.
    /// This allows the main CLI to dynamically build subcommands.
    pub fn register_petal<T: PetalCli + 'static>(&mut self, petal_name: &str, handler: T) {
        self.handlers
            .insert(petal_name.to_string(), Box::new(handler));
    }
}
