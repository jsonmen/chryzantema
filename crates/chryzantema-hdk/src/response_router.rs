use chryzantema_error::ClientError;
use chryzantema_proto::Event;
use dashmap::DashMap;
use moka::future::Cache;
use std::time::Duration;
use tokio::sync::{Mutex, oneshot};
use tokio::time::timeout;

pub struct ResponseRouter {
    ready: Cache<u64, Event>,
    waiters: DashMap<u64, oneshot::Sender<Event>>,
    event_ttl: Duration,
    handoff: Mutex<()>,
}

impl ResponseRouter {
    pub fn new(event_cache_size: u64, event_ttl_sec: u64) -> Self {
        let event_ttl = Duration::from_secs(event_ttl_sec);
        let ready = Cache::builder()
            .time_to_live(event_ttl)
            .max_capacity(event_cache_size)
            .build();

        Self {
            ready,
            waiters: DashMap::new(),
            event_ttl,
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

        match timeout(self.event_ttl, rx).await {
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
