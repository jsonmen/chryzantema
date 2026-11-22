use async_trait::async_trait;
use chryzantema_error::{ChryzantemaError, EventError};
use chryzantema_proto::{PetalConfig, PetalMetadata, ResolvedConfig};
use chryzantema_traits::DynamicPetal;
use chryzantema_types::Types;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

pub type EventResultFuture =
    Pin<Box<dyn Future<Output = Result<Types, EventError>> + Send + 'static>>;

pub type AsyncEventCallback<Ctx> = Box<dyn Fn(Types, &Ctx) -> EventResultFuture + Send + Sync>;

#[async_trait]
// Bounds moved to the trait itself to guarantee thread-safety for all implementers
pub trait PetalContext: Send + Sync + 'static {
    async fn apply_config(
        &mut self,
        config: Option<ResolvedConfig>,
    ) -> Result<(), ChryzantemaError>;
}

pub struct Petal<Ctx> {
    pub name: String,
    pub context: Ctx,
    pub events: HashMap<String, AsyncEventCallback<Ctx>>,
    pub produce_metadata: Box<dyn Fn() -> PetalMetadata + Send + Sync + 'static>,
    pub produce_config: Box<dyn Fn() -> Option<PetalConfig> + Send + Sync + 'static>,
}

impl<Ctx> Petal<Ctx>
where
    Ctx: PetalContext,
{
    /// Basic constructor that clones the provided metadata and defaults config to None
    pub fn new(name: impl Into<String>, metadata: PetalMetadata, context: Ctx) -> Self
    where
        PetalMetadata: Clone,
    {
        Self::new_with_factory(name, move || metadata.clone(), || None, context)
    }

    /// Advanced constructor allowing custom factories for both metadata and config
    pub fn new_with_factory<F, G>(
        name: impl Into<String>,
        produce_metadata: F,
        produce_config: G,
        context: Ctx,
    ) -> Self
    where
        F: Fn() -> PetalMetadata + Send + Sync + 'static,
        G: Fn() -> Option<PetalConfig> + Send + Sync + 'static,
    {
        Self {
            name: name.into(),
            context,
            events: HashMap::new(),
            produce_metadata: Box::new(produce_metadata),
            produce_config: Box::new(produce_config),
        }
    }

    /// Registers an event handler with idiomatic string conversion
    pub fn register_event<F>(&mut self, event_name: impl Into<String>, handler: F)
    where
        F: Fn(Types, &Ctx) -> EventResultFuture + Send + Sync + 'static,
    {
        self.events.insert(event_name.into(), Box::new(handler));
    }
}

#[async_trait]
impl<Ctx> DynamicPetal for Petal<Ctx>
where
    Ctx: PetalContext,
{
    fn name(&self) -> &str {
        &self.name
    }

    async fn dispatch_event(
        &self,
        event_name: &str,
        payload: Types,
    ) -> Result<Types, ChryzantemaError> {
        let handler =
            self.events
                .get(event_name)
                .ok_or_else(|| ChryzantemaError::EventNotFound {
                    petal_name: self.name.clone(),
                    event_name: event_name.to_string(),
                })?;

        // Map the EventError to ChryzantemaError, injecting petal/event names
        handler(payload, &self.context)
            .await
            .map_err(|err| match err {
                EventError::Inference(source) => ChryzantemaError::Inference {
                    petal_name: self.name.clone(),
                    event_name: event_name.to_string(),
                    source,
                },
                EventError::Petal(source) => ChryzantemaError::Petal {
                    petal_name: self.name.clone(),
                    event_name: event_name.to_string(),
                    source,
                },
            })
    }

    async fn metadata(&self) -> Result<PetalMetadata, ChryzantemaError> {
        Ok((self.produce_metadata)())
    }

    async fn config(&self) -> Result<Option<PetalConfig>, ChryzantemaError> {
        Ok((self.produce_config)())
    }

    async fn apply_config(
        &mut self,
        config: Option<ResolvedConfig>,
    ) -> Result<(), ChryzantemaError> {
        self.context.apply_config(config).await
    }
}
