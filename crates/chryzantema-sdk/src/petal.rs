use async_trait::async_trait;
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

pub struct PetalStruct<Ctx> {
    pub name: String,
    pub context: Ctx,
    pub events: HashMap<String, AsyncEventCallback<Ctx>>,
}

impl<Ctx> PetalStruct<Ctx> {
    pub fn new(name: &str, context: Ctx) -> Self {
        Self {
            name: name.to_string(),
            context,
            events: HashMap::new(),
        }
    }

    pub fn register_event<F>(&mut self, event_name: &str, handler: F)
    where
        F: Fn(
                Types,
                &Ctx,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = anyhow::Result<Types>> + Send + 'static>,
            > + Send
            + Sync
            + 'static,
    {
        self.events
            .insert(event_name.to_string(), Box::new(handler));
    }
}

#[async_trait]
impl<Ctx: Send + Sync + 'static> DynamicPetal for PetalStruct<Ctx> {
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
}
