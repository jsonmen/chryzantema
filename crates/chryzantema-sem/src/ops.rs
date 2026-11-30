use crate::{ApprovalEvent, SpecialEventManager, StreamEvent, StreamManager};
use chryzantema_config::{
    DEFAULT_STREAM_BUFFER_SIZE, DEFAULT_STREAM_CHANNEL_SIZE, public_server_config,
};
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

    let (stream_channel_size, stream_buffer_size) = match public_server_config() {
        Some(cfg) => (
            cfg.stream_channel_size.max(1),
            cfg.stream_buffer_size.max(1),
        ),
        None => (DEFAULT_STREAM_CHANNEL_SIZE, DEFAULT_STREAM_BUFFER_SIZE),
    };

    let (event, tx) = StreamEvent::new(stream_channel_size);

    manager.emit(event.into_kind()).await?;

    Ok(StreamManager::new(stream_buffer_size, tx))
}
