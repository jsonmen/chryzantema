use crate::{ApprovalEvent, SpecialEventManager, StreamEvent, StreamManager};
use chryzantema_config::public_server_config;
use chryzantema_error::PetalError;
use chryzantema_types::Types;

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
    let psc = public_server_config()
        .ok_or(PetalError::custom("Public Server Config isn't initialized"))?;

    let (event, tx) = StreamEvent::new(psc.stream_channel_size);

    manager.emit(event.into_kind()).await?;

    Ok(StreamManager::new(psc.stream_buffer_size, tx))
}
