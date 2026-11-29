use crate::StreamBatch;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug)]
pub struct SpecialEvent {
    pub event_id: u64,
    pub kind: SpecialEventKind,
}

#[derive(Serialize, Deserialize, Debug)]
pub enum StreamAction {
    Start,
    Continue,
    End,
}

#[derive(Serialize, Deserialize, Debug)]
pub enum ApprovalAction {
    Ask,
    Yes,
    No,
}

#[derive(Debug)]
pub enum SpecialEventKind {
    Approval(ApprovalAction, Option<ApprovalEvent>),
    Stream(StreamEvent),
}

#[derive(Serialize, Deserialize, Debug)]
pub enum SpecialEventPayload {
    ApprovalEvent {
        action: ApprovalAction,
        message: Option<String>,
    },
    Stream {
        action: StreamAction,
        payload: Option<chryzantema_types::Types>,
    },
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
        SpecialEventKind::Approval(ApprovalAction::Ask, Some(self))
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
