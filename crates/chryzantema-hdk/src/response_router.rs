use crate::error::ClientError;
use chryzantema_proto::Event;
use dashmap::DashMap;
use moka::future::Cache;
use std::time::Duration;
use tokio::sync::{Mutex, oneshot};
use tokio::time::timeout;

const EVENT_TTL: Duration = Duration::from_secs(120);
const MAX_CAPACITY: u64 = 4096;

pub struct ResponseRouter {
    ready: Cache<u64, Event>,
    waiters: DashMap<u64, oneshot::Sender<Event>>,
    handoff: Mutex<()>,
}

impl ResponseRouter {
    pub fn new() -> Self {
        let ready = Cache::builder()
            .time_to_live(EVENT_TTL)
            .max_capacity(MAX_CAPACITY)
            .build();

        Self {
            ready,
            waiters: DashMap::new(),
            handoff: Mutex::new(()),
        }
    }

    pub async fn recv_event(&self, event_id: u64) -> Result<Event, ClientError> {
        let rx = {
            let _guard = self.handoff.lock().await;

            if let Some(event) = self.ready.remove(&event_id).await {
                return Ok(event);
            }

            let (tx, rx) = oneshot::channel();
            self.waiters.insert(event_id, tx);
            rx
        };

        match timeout(EVENT_TTL, rx).await {
            Ok(Ok(event)) => Ok(event),
            Ok(Err(_closed)) => {
                self.waiters.remove(&event_id);
                Err(ClientError::EventReceiverDropped)
            }
            Err(_elapsed) => {
                self.waiters.remove(&event_id);
                Err(ClientError::EventReceiveTimeout)
            }
        }
    }

    pub async fn send_event(&self, event: Event) {
        let _guard = self.handoff.lock().await;

        match self.waiters.remove(&event.id) {
            Some((_, tx)) => {
                if let Err(event) = tx.send(event) {
                    self.ready.insert(event.id, event).await;
                }
            }
            None => {
                self.ready.insert(event.id, event).await;
            }
        }
    }
}
