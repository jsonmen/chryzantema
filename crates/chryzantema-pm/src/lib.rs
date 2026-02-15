mod bootstrap;

pub use bootstrap::{initialize_cli, initialize_system};
use chryzantema_sdk::{Event, Petal, PetalCli, Types};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, mpsc, oneshot};

pub struct PetalManager {
    pub petals: HashMap<String, Arc<Mutex<dyn Petal>>>,
    pub petal_senders: HashMap<String, mpsc::Sender<(Event, oneshot::Sender<Types>)>>,
}

impl PetalManager {
    pub fn new() -> Self {
        let petals: HashMap<String, Arc<Mutex<dyn Petal>>> = HashMap::new();
        let petal_senders: HashMap<String, mpsc::Sender<(Event, oneshot::Sender<Types>)>> =
            HashMap::new();

        Self {
            petals,
            petal_senders,
        }
    }
    pub fn register_petal<T: Petal + 'static>(&mut self, petal_name: &str, petal: T) {
        let petal_arc: Arc<Mutex<dyn Petal>> = Arc::new(Mutex::new(petal));

        let petal_for_worker = Arc::clone(&petal_arc);
        let (tx, mut rx) = mpsc::channel::<(Event, oneshot::Sender<Types>)>(32);

        tokio::spawn(async move {
            while let Some((event, res_tx)) = rx.recv().await {
                let mut petal_lock = petal_for_worker.lock().await;
                let response = match petal_lock.handle_event(event).await {
                    Ok(result) => result,
                    Err(e) => Types::ErrorMessage(format!("Petal error: {}", e)),
                };
                let _ = res_tx.send(response);
            }
        });

        self.petals.insert(petal_name.to_string(), petal_arc);
        self.petal_senders.insert(petal_name.to_string(), tx);
    }
}

pub struct PetalCliManager {
    pub handlers: HashMap<String, Box<dyn PetalCli>>,
}

impl PetalCliManager {
    pub fn new() -> Self {
        Self {
            handlers: HashMap::new(),
        }
    }

    pub fn register_petal<T: PetalCli + 'static>(&mut self, petal_name: &str, handler: T) {
        self.handlers
            .insert(petal_name.to_string(), Box::new(handler));
    }
}
