use crate::{ApprovalEvent, SPECIAL_EVENT_MANAGER, SpecialEvent, StreamEvent, StreamManager};
use chryzantema_error::PetalError;
use chryzantema_types::Types;
use tokio::sync::{mpsc, oneshot};

const DEFAULT_STREAM_BUFFER_SIZE: usize = 32;
const DEFAULT_STREAM_CHANNEL_SIZE: usize = 16;

pub async fn request_approval(message: impl Into<String>) -> Result<bool, PetalError> {
    // 1. Grab a cloned sender out of the task-local manager (cannot hold task_local ref across .await)
    let manager = SPECIAL_EVENT_MANAGER
        .try_with(|m| m.clone())
        .map_err(|_| PetalError::custom("request_approval called outside of an active event"))?;

    let (approval_tx, approval_rx) = oneshot::channel::<Types>();

    // 2. Dispatch the approval prompt to the client's connection handler
    manager
        .add_special_event(SpecialEvent::Approval(ApprovalEvent {
            message: message.into(),
            approval_tx,
        }))
        .await;

    // 3. Stall until the client responds with a Types payload
    let response = approval_rx.await.map_err(|_| {
        PetalError::custom("Client disconnected before providing an approval response")
    })?;

    // 4. Interpret the Types response as a boolean
    match response {
        Types::Success => Ok(true),
        Types::Error(_) => Ok(false),
        other => Err(PetalError::incorrect_dt(
            "Types::Success | Types::Error(_)",
            &format!("{other:?}"),
        )),
    }
}

pub async fn stream_init() -> Result<StreamManager, PetalError> {
    // 1. Clone the manager out of task-local storage
    let manager = SPECIAL_EVENT_MANAGER
        .try_with(|m| m.clone())
        .map_err(|_| PetalError::custom("stream_init called outside of an active event"))?;

    // 2. Create the channel pair: StreamManager keeps `tx`, connection loop gets `rx`
    let (tx, rx) = mpsc::channel(DEFAULT_STREAM_CHANNEL_SIZE);

    manager
        .add_special_event(SpecialEvent::Stream(StreamEvent { receiver: rx }))
        .await;

    // 3. Return the StreamManager ready for `.send()` and `.flush()` calls
    Ok(StreamManager::new(DEFAULT_STREAM_BUFFER_SIZE, tx))
}
