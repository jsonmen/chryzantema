use serde::{Serialize, Deserialize};
use tokio::net::UnixStream;
use tokio::io::AsyncWriteExt;

#[derive(Serialize, Deserialize)]
pub struct Event {
    pub petal_name: String,
    pub event_name: String, // For the future where single petal has multiple events to handle
    pub payload: Vec<u8>,
}

pub async fn send_event(mut stream: UnixStream, event: &Event) -> anyhow::Result<()> {
    stream.write_all(&serde_json::to_vec(&event)?).await?;
    Ok(())
}
