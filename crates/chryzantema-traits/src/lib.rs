use async_trait::async_trait;
use chryzantema_error::ChryzantemaError;
use chryzantema_proto::{PetalConfig, PetalMetadata, ResolvedConfig};
use chryzantema_types::Types;

#[async_trait]
pub trait DynamicPetal: Send + Sync + 'static {
    fn name(&self) -> &str;
    async fn dispatch_event(
        &self,
        event_name: &str,
        payload: Types,
    ) -> Result<Types, ChryzantemaError>;
    async fn metadata(&self) -> Result<PetalMetadata, ChryzantemaError>;
    async fn config(&self) -> Result<Option<PetalConfig>, ChryzantemaError>;
    async fn apply_config(
        &mut self,
        config: Option<ResolvedConfig>,
    ) -> Result<(), ChryzantemaError>;
}
