use async_trait::async_trait;
use chryzantema_proto::{PetalConfig, PetalMetadata, ResolvedConfig};
use chryzantema_traits::DynamicPetal;
use chryzantema_types::Types;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

pub type AsyncEventCallback<Ctx> = Box<
    dyn Fn(Types, &Ctx) -> Pin<Box<dyn Future<Output = anyhow::Result<Types>> + Send + 'static>>
        + Send
        + Sync,
>;

#[async_trait]
pub trait PetalContext {
    async fn apply_config(&mut self, config: Option<ResolvedConfig>) -> anyhow::Result<()>;
}

pub struct Petal<Ctx: PetalContext> {
    pub name: String,
    pub context: Ctx,
    pub events: HashMap<String, AsyncEventCallback<Ctx>>,
    // Use a boxed trait object to avoid generic proliferation and enforce Send + Sync
    pub produce_metadata: Box<dyn Fn() -> PetalMetadata + Send + Sync + 'static>,
}

impl<Ctx: PetalContext> Petal<Ctx> {
    /// Creates a new Petal with a static metadata value.
    /// Note: `PetalMetadata` must implement `Clone` because the metadata
    /// may be requested multiple times via the `metadata(&self)` method.
    pub fn new(name: &str, metadata: PetalMetadata, context: Ctx) -> Self
    where
        PetalMetadata: Clone,
    {
        Self {
            name: name.to_string(),
            context,
            events: HashMap::new(),
            produce_metadata: Box::new(move || metadata.clone()),
        }
    }

    /// Creates a new Petal with a custom metadata-producing closure.
    /// Use this if `PetalMetadata` is not `Clone` or needs to be
    /// dynamically generated/fetched on each call.
    pub fn new_with_factory<F>(name: &str, produce_metadata: F, context: Ctx) -> Self
    where
        F: Fn() -> PetalMetadata + Send + Sync + 'static,
    {
        Self {
            name: name.to_string(),
            context,
            events: HashMap::new(),
            produce_metadata: Box::new(produce_metadata),
        }
    }

    pub fn register_event<F>(&mut self, event_name: &str, handler: F)
    where
        F: Fn(Types, &Ctx) -> Pin<Box<dyn Future<Output = anyhow::Result<Types>> + Send + 'static>>
            + Send
            + Sync
            + 'static,
    {
        self.events
            .insert(event_name.to_string(), Box::new(handler));
    }
}

#[async_trait]
impl<Ctx: PetalContext + Send + Sync + 'static> DynamicPetal for Petal<Ctx> {
    fn name(&self) -> &str {
        &self.name
    }

    async fn dispatch_event(&self, event_name: &str, payload: Types) -> anyhow::Result<Types> {
        match self.events.get(event_name) {
            Some(handler) => {
                // Execute the closure passing the strongly-typed context reference
                handler(payload, &self.context).await
            }
            None => anyhow::bail!("Event '{}' not registered", event_name),
        }
    }

    async fn metadata(&self) -> PetalMetadata {
        (self.produce_metadata)()
    }
    async fn config(&self) -> Option<PetalConfig> {
        None
    }
    async fn apply_config(&mut self, config: Option<ResolvedConfig>) -> anyhow::Result<()> {
        self.context.apply_config(config).await
    }
}
