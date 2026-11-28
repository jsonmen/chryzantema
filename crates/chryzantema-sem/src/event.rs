use crate::StreamBatch;
use tokio::sync::{mpsc, oneshot};

#[derive(Debug)]
pub struct SpecialEvent {
    pub event_id: u64,
    pub kind: SpecialEventKind,
}

#[derive(Debug)]
pub enum SpecialEventKind {
    Approval(ApprovalEvent),
    Stream(StreamEvent),
}

#[derive(Debug)]
pub struct ApprovalEvent {
    pub message: String,
    pub approval_tx: oneshot::Sender<chryzantema_types::Types>,
}

#[derive(Debug)]
pub struct StreamEvent {
    pub receiver: mpsc::Receiver<StreamBatch>,
}

impl ApprovalEvent {
    /// Creates an approval event and a receiver to await the client's decision.
    pub fn new(message: impl Into<String>) -> (Self, oneshot::Receiver<chryzantema_types::Types>) {
        let (approval_tx, approval_rx) = oneshot::channel();
        (
            Self {
                message: message.into(),
                approval_tx,
            },
            approval_rx,
        )
    }

    pub fn into_kind(self) -> SpecialEventKind {
        SpecialEventKind::Approval(self)
    }
}

impl StreamEvent {
    pub fn new(channel_size: usize) -> (Self, mpsc::Sender<StreamBatch>) {
        let (tx, rx) = mpsc::channel(channel_size);
        (Self { receiver: rx }, tx)
    }

    pub fn into_kind(self) -> SpecialEventKind {
        SpecialEventKind::Stream(self)
    }
}
