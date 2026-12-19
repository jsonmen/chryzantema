pub mod config;
pub mod context_manager;
pub mod events;
pub mod metadata;
pub mod session;
pub mod utils;

use context_manager::ContextManager;
use events::register_events;
use session::LlamaCppContext;

use arc_swap::ArcSwap;
use chryzantema_petal::{PETAL_REGISTRY, Petal, PetalEntry};
use dashmap::DashMap;
use linkme::distributed_slice;
use llama_cpp_2::llama_backend::LlamaBackend;
use std::sync::Arc;

pub fn bootstrap_llama_cpp() -> Petal<LlamaCppContext> {
    let context = LlamaCppContext {
        backend: Arc::new(LlamaBackend::init().expect("llama.cpp backend initialization failure")),
        config: None,
        active_sessions: Arc::new(DashMap::new()),
        current_model_name: Arc::new(ArcSwap::from_pointee(None)),
    };
    let mut plugin =
        Petal::new_with_factory("llama-cpp", metadata::metadata, config::config, context);
    register_events(&mut plugin);

    plugin
}

#[distributed_slice(PETAL_REGISTRY)]
static LLAMA_CPP_ENTRY: PetalEntry = PetalEntry {
    name: "llama-cpp",
    create_petal: || Box::new(bootstrap_llama_cpp()),
};
