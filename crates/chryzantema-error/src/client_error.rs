use crate::{ChryzantemaError, CommunicationError};
use chryzantema_types::Types;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ClientError {
    #[error("Event receiver in ResponseRouter timeout")]
    EventReceiveTimeout,
    #[error("Event receiver in ResponseRouter got unexpectedly dropped")]
    EventReceiverDropped,
    #[error("{0}")]
    Chryzantema(#[from] ChryzantemaError),
    #[error("{0}")]
    Communication(#[from] CommunicationError),
    #[error("{0}")]
    IO(#[from] std::io::Error),
    #[error(
        "Incorrect datatype for payload: supposed to get {desired_payload:?}, got {received_payload:?}"
    )]
    ReceivedIncorrentPayload {
        desired_payload: String,
        received_payload: String,
    },
    #[error("Failed to deserialize payload from Value; Error: {source}")]
    ValuePayloadDeserialization {
        #[source]
        source: serde_json::Error,
    },
    #[error(
        "Incompatible core version; Current version: {current_version}; Desired version: {desired_version}"
    )]
    IncompatibleCoreVersion {
        current_version: String,
        desired_version: String,
    },
    #[error("Write thread was unexpectedly dropped; Event: {0}")]
    EventSend(String),
    #[error("Stream sender was unexpectedly dropped; Id: {0}")]
    StreamSender(u64),
    #[error("Stream receiver was unexpectedly dropped; Event Payload: {0:?}")]
    StreamSend(Types),
    #[error("Stream receiver was already consumed or not found; Id: {0}")]
    StreamReceiver(u64),
    #[error("Stream already exists; Id: {0}")]
    StreamAlreadyExists(u64),
    #[error("Stream not found; Id: {0}")]
    StreamNotFound(u64),
    #[error("Stream payload arrived empty; Id: {0}")]
    EmptyStreamPayload(u64),
    #[error("Client isn't connected to any socket")]
    NotConnected,
    #[error("Received empty approval message for event {0}")]
    EmptyApprovalMessage(u64),
    #[error("Client cannot receive approval action {action:?} for event {event_id}")]
    UnexpectedApprovalAction { event_id: u64, action: String },
    #[error("Stream {event_id} received action {action:?} before StreamAction::Start")]
    StreamNotStarted { event_id: u64, action: String },
    #[error("{0}")]
    Custom(String),
}

impl ClientError {
    pub fn incorrect_dt(desired_payload: &str, received_payload: &str) -> Self {
        ClientError::ReceivedIncorrentPayload {
            desired_payload: desired_payload.to_string(),
            received_payload: received_payload.to_string(),
        }
    }
    pub fn send_err<T: std::fmt::Debug>(event: T) -> Self {
        ClientError::EventSend(format!("{event:?}"))
    }

    pub fn payload_de(source: serde_json::Error) -> Self {
        ClientError::ValuePayloadDeserialization { source }
    }

    pub fn custom(err: &str) -> Self {
        ClientError::Custom(err.to_string())
    }
}
