use crate::types::Types;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Represents a single unit of communication between the CLI and the Core.
#[derive(Serialize, Deserialize, Clone)]
pub struct Event {
    pub petal_name: String,
    pub event_name: String,
    pub model_name: Option<String>,
    pub payload: Types,
}

/// Serializes and sends an event over an asynchronous stream.
/// It uses a 4-byte big-endian length prefix so the receiver knows how much to read.
pub async fn send_event<W>(writer: &mut W, event: &Event) -> anyhow::Result<()>
where
    W: AsyncWrite + Unpin,
{
    // Convert the event to JSON bytes
    let payload = serde_json::to_vec(&event)?;
    let len = payload.len() as u32;
    println!("\n|| Server Send: Len: {:?} ||\n", len);

    // Send the size first (framing), then the actual data
    writer.write_all(&len.to_be_bytes()).await?;
    writer.write_all(&payload).await?;
    Ok(())
}

/// Receives and deserializes an event from an asynchronous stream.
/// It first reads the 4-byte header to determine the incoming message size.
pub async fn receive_event<R>(reader: &mut R) -> anyhow::Result<Event>
where
    R: AsyncRead + Unpin,
{
    // Read the 4-byte length header
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf) as usize;
    println!("\n|| Server Recieve: Len: {:?} ||\n", len);

    // Allocate exact buffer size and read the payload
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;

    // Deserialize JSON back into an Event struct
    Ok(serde_json::from_slice(&payload)?)
}
