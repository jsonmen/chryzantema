use async_trait::async_trait;
use chryzantema_error::ChryzantemaError;
use chryzantema_proto::{Event, PetalConfig, PetalMetadata, ResolvedConfig};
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

#[deprecated]
/// The command-line interface trait for petals.
pub trait PetalCli {
    /// Returns a clap::Command defining the subcommands and flags for this petal.
    fn build_command(&self) -> clap::Command;

    /// Maps clap's ArgMatches back into a system Event to be sent to the Core.
    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<Event>;
}
