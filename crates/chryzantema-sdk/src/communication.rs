use serde::{Serialize, Deserialize};
use crate::types::Types;
use tokio::io::{AsyncWrite, AsyncWriteExt, AsyncRead, AsyncReadExt};


#[derive(Serialize, Deserialize, Clone)]
pub struct Event {
    pub petal_name: String,
    pub event_name: String, // For the future where single petal has multiple events to handle
    pub payload: Types,
}

pub async fn send_event<W>(writer: &mut W, event: &Event) -> anyhow::Result<()> 
where 
    W: AsyncWrite + Unpin 
{
    let payload = serde_json::to_vec(&event)?;
    let len = payload.len() as u32;

    writer.write_all(&len.to_be_bytes()).await?;
    writer.write_all(&payload).await?;
    Ok(())
}

pub async fn receive_event<R>(reader: &mut R) -> anyhow::Result<Event> 
where 
    R: AsyncRead + Unpin 
{
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf) as usize;

    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;

    Ok(serde_json::from_slice(&payload)?)
}
