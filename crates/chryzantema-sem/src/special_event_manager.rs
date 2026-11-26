use crate::SpecialEvent;
use tokio::sync::mpsc;

#[derive(Clone)]
pub struct SpecialEventManager {
    sender: mpsc::Sender<SpecialEvent>,
}

impl SpecialEventManager {
    pub fn new(event_channel_size: usize) -> (mpsc::Receiver<SpecialEvent>, Self) {
        let (tx, rx) = mpsc::channel(event_channel_size);
        (rx, Self { sender: tx })
    }

    pub async fn add_special_event(&self, event: SpecialEvent) {
        if self.sender.send(event).await.is_err() {
            tracing::warn!(
                "Special event receiver dropped! Restart server if you need special events!"
            );
        }
    }
}
