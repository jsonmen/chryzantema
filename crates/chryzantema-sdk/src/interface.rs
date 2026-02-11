use crate::types::Types;
use serde::{Serialize, Deserialize};
use async_trait::async_trait;
use anyhow::{self, Result};

#[async_trait]
pub trait Petal: Send + Sync {
    async fn handle_event(&mut self, m: Types) -> anyhow::Result<Types>;
}

#[derive(Serialize, Deserialize)]
pub struct Event {
    pub namespace: String,
    pub event_type: String,
    pub payload: Vec<u8>,
}
