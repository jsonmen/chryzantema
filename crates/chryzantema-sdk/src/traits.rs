use crate::{Event, Types};
use async_trait::async_trait;

#[async_trait]
pub trait Petal: Send + Sync {
    async fn handle_event(&mut self, event: Event) -> anyhow::Result<Types>;
    fn supported_events(&self) -> Vec<String>;
}

pub trait PetalCli {
    fn build_command(&self) -> clap::Command;

    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<Event>;
}
