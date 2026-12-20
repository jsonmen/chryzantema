use crate::{SPECIAL_EVENT_MANAGER, SpecialEvent, SpecialEventKind};
use chryzantema_error::PetalError;
use tokio::sync::mpsc;

#[derive(Clone)]
pub struct SpecialEventManager {
    event_id: u64,
    sender: mpsc::Sender<SpecialEvent>,
}

impl SpecialEventManager {
    pub fn new(event_id: u64, sender: mpsc::Sender<SpecialEvent>) -> Self {
        Self { event_id, sender }
    }

    pub fn current() -> Result<Self, PetalError> {
        SPECIAL_EVENT_MANAGER
            .try_with(Clone::clone)
            .map_err(|_| PetalError::custom("Special event called outside of an active event"))
    }

    pub async fn emit(&self, kind: SpecialEventKind) -> Result<(), PetalError> {
        let envelope = SpecialEvent {
            event_id: self.event_id,
            kind,
        };

        self.sender.send(envelope).await.map_err(|_| {
            tracing::warn!(
                "Special event receiver dropped; restart server if special events are required"
            );
            PetalError::custom("Special event receiver dropped")
        })
    }
}
