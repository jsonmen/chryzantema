use chryzantema_error::PetalError;
use chryzantema_types::Types;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

pub struct StreamManager {
    buffer_size: usize,
    tx: mpsc::Sender<StreamBatch>,
    buffer: Vec<Types>,
}

impl StreamManager {
    pub fn new(buffer_size: usize, tx: mpsc::Sender<StreamBatch>) -> Self {
        Self {
            buffer_size,
            tx,
            buffer: Vec::with_capacity(buffer_size),
        }
    }

    pub async fn send(&mut self, value: Types) -> Result<(), PetalError> {
        self.buffer.push(value);
        if self.buffer.len() >= self.buffer_size {
            self.flush().await?;
        }
        Ok(())
    }

    /// Sends any remaining buffered items and clears the buffer
    pub async fn flush(&mut self) -> Result<(), PetalError> {
        if self.buffer.is_empty() {
            return Ok(());
        }

        let batch = std::mem::replace(&mut self.buffer, Vec::with_capacity(self.buffer_size));

        self.tx.send(StreamBatch::new(batch)).await.map_err(|_| {
            PetalError::custom("Stream receiver was closed before batch could be received")
        })?;

        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub struct StreamBatch {
    batch: Vec<Types>,
}
impl StreamBatch {
    pub fn new(batch: Vec<Types>) -> Self {
        Self { batch }
    }
}

#[derive(Serialize, Deserialize)]
pub enum StreamAction {
    Start,
    Continue,
    End,
}
