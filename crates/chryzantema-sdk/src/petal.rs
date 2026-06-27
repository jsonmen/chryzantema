use crate::Types;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

pub type AsyncEventCallback<Ctx> = Box<
    dyn Fn(Types, &Ctx) -> Pin<Box<dyn Future<Output = anyhow::Result<Types>> + Send + 'static>>
        + Send
        + Sync,
>;
pub struct PetalStruct<Ctx> {
    pub petal_name: String,
    pub context: Ctx,
    pub events: HashMap<String, AsyncEventCallback<Ctx>>,
}
impl<Ctx> PetalStruct<Ctx> {
    /// Constructor creating our base parent plugin wrapping a child's unique context
    pub fn new(petal_name: &str, context: Ctx) -> Self {
        Self {
            petal_name: petal_name.to_string(),
            context,
            events: HashMap::new(),
        }
    }

    /// Reusable registration function that users can call over and over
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

    /// Global trigger method to find and execute an event
    pub async fn dispatch(&self, event_name: &str, payload: Types) -> anyhow::Result<Types> {
        let handler = self
            .events
            .get(event_name)
            .ok_or_else(|| anyhow::anyhow!("Event '{}' not registered", event_name))?;

        // Execute the boxed future, passing our specific context down into it!
        handler(payload, &self.context).await
    }
}
