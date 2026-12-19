pub mod auth;
mod config;
mod context_manager;
mod context_session;
mod events;
mod metadata;
mod model_session;
mod petal_context;

pub(crate) use auth::resolve_openai_api_key;
use chryzantema_petal::{PETAL_REGISTRY, Petal, PetalEntry};
pub(crate) use context_manager::OpenAiContextManager;
pub(crate) use context_session::OpenAiContextSession;
use events::register_events;
use linkme::distributed_slice;
pub(crate) use model_session::OpenAiSession;
pub(crate) use petal_context::OpenAiContext;

fn bootstrap_openai_api() -> Petal<OpenAiContext> {
    let context = OpenAiContext::new().unwrap();
    let mut plugin =
        Petal::new_with_factory("openai-api", metadata::metadata, config::config, context);
    register_events(&mut plugin);
    plugin
}

#[distributed_slice(PETAL_REGISTRY)]
static OPEN_AI_API_ENTRY: PetalEntry = PetalEntry {
    name: "openai-api",
    create_petal: || Box::new(bootstrap_openai_api()),
};
