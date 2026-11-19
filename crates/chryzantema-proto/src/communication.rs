use crate::Event;
use chryzantema_error::{ChryzantemaError, CommunicationError};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tracing::instrument;
/// Serializes and sends an event over an asynchronous stream.
/// It uses a 4-byte big-endian length prefix so the receiver knows how much to read.
#[instrument(level = "info", skip(writer))]
pub async fn send_event<W>(writer: &mut W, event: &Event) -> Result<(), CommunicationError>
where
    W: AsyncWrite + Unpin,
{
    // Convert the event to JSON bytes
    let payload =
        serde_json::to_vec(event).map_err(|e| CommunicationError::event_json_ser(event, e))?;
    let len = payload.len() as u32;

    // Send the size first (framing), then the actual data
    writer
        .write_all(&len.to_be_bytes())
        .await
        .map_err(|e| CommunicationError::w_sock(&len.to_string(), e))?;
    writer
        .write_all(&payload)
        .await
        .map_err(|e| CommunicationError::w_sock(&*String::from_utf8_lossy(&payload), e))?;
    Ok(())
}

/// Receives and deserializes an event from an asynchronous stream.
/// It first reads the 4-byte header to determine the incoming message size.
#[instrument(level = "info", skip(reader))]
pub async fn receive_event<R>(reader: &mut R) -> Result<Event, CommunicationError>
where
    R: AsyncRead + Unpin + std::fmt::Debug,
{
    // Read the 4-byte length header
    let mut len_buf = [0u8; 4];
    reader
        .read_exact(&mut len_buf)
        .await
        .map_err(|e| CommunicationError::r_sock(e))?;
    let len = u32::from_be_bytes(len_buf) as usize;

    // Allocate exact buffer size and read the payload
    let mut payload = vec![0u8; len];
    reader
        .read_exact(&mut payload)
        .await
        .map_err(|e| CommunicationError::r_sock(e))?;
    // Deserialize JSON back into an Event struct
    let event: Event = serde_json::from_slice(&payload)
        .map_err(|e| CommunicationError::event_json_de(&payload, e))?;

    tracing::info!(petal = %event.petal_name, event = %event.event_name, "Event deserialized");

    Ok(event)
}
