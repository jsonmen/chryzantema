use crate::{ApprovalEvent, SpecialEventManager, StreamEvent, StreamManager};
use chryzantema_error::PetalError;
use chryzantema_types::Types;

const DEFAULT_STREAM_BUFFER_SIZE: usize = 32;
const DEFAULT_STREAM_CHANNEL_SIZE: usize = 16;

pub async fn request_approval(message: impl Into<String>) -> Result<bool, PetalError> {
    let manager = SpecialEventManager::current()?;
    let (event, approval_rx) = ApprovalEvent::new(message);

    manager.emit(event.into_kind()).await?;

    let response = approval_rx.await.map_err(|_| {
        PetalError::custom("Client disconnected before providing an approval response")
    })?;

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
    let manager = SpecialEventManager::current()?;
    let (event, tx) = StreamEvent::new(DEFAULT_STREAM_CHANNEL_SIZE);

    manager.emit(event.into_kind()).await?;

    Ok(StreamManager::new(DEFAULT_STREAM_BUFFER_SIZE, tx))
}
