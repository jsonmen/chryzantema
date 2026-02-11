use crate::types::Types;
use serde::{Serialize, Deserialize};
use async_trait::async_trait;

#[async_trait]
pub trait Petal: Send + Sync {
    async fn handle_event(&mut self, m: Types) -> anyhow::Result<Types>;
}
