use crate::StreamBatch;
use tokio::sync::{mpsc, oneshot};

pub enum SpecialEvent {
    Approval(ApprovalEvent),
    Stream(StreamEvent),
}

pub struct ApprovalEvent {
    pub message: String,
    pub approval_tx: oneshot::Sender<chryzantema_types::Types>,
}

pub struct StreamEvent {
    pub receiver: mpsc::Receiver<StreamBatch>,
}
