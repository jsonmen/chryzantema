use crate::{PetalKind, Types};
use async_trait::async_trait;
use chryzantema_proto::Event;

#[async_trait]
pub trait DynamicPetal: Send + Sync + 'static {
    fn name(&self) -> &str;

    async fn dispatch_event(&self, event_name: &str, payload: Types) -> anyhow::Result<Types>;
}
/// The core logic trait for petals.
/// Must be Send + Sync because it lives in an Arc<Mutex<T>> across threads.
#[async_trait]
pub trait Petal: Send + Sync {
    /// Processes an incoming event and returns a result payload.
    async fn handle_event(&mut self, event: Event) -> anyhow::Result<Types>;

    /// Returns a list of event names this petal can handle.
    /// Useful for discovery and documentation.
    fn supported_events(&self) -> Vec<String>;

    fn kind(&self) -> PetalKind;
}

/// The command-line interface trait for petals.
pub trait PetalCli {
    /// Returns a clap::Command defining the subcommands and flags for this petal.
    fn build_command(&self) -> clap::Command;

    /// Maps clap's ArgMatches back into a system Event to be sent to the Core.
    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<Event>;
}
