use async_trait::async_trait;
use chryzantema_proto::{Event, PetalConfig, PetalMetadata, ResolvedConfig};
use chryzantema_types::Types;

#[async_trait]
pub trait DynamicPetal: Send + Sync + 'static {
    fn name(&self) -> &str;

    async fn dispatch_event(&self, event_name: &str, payload: Types) -> anyhow::Result<Types>;
    async fn metadata(&self) -> PetalMetadata;
    async fn config(&self) -> Option<PetalConfig>;
    async fn apply_config(&mut self, config: Option<ResolvedConfig>) -> anyhow::Result<()>;
}

#[deprecated]
/// The command-line interface trait for petals.
pub trait PetalCli {
    /// Returns a clap::Command defining the subcommands and flags for this petal.
    fn build_command(&self) -> clap::Command;

    /// Maps clap's ArgMatches back into a system Event to be sent to the Core.
    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<Event>;
}
