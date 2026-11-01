pub mod cli;
pub mod context_manager;
pub mod events;
pub mod metadata;
pub mod session;
pub mod utils;

use cli::LlamaCppCli;
use context_manager::ContextManager;
use events::register_events;
use session::LlamaCppContext;

use chryzantema_petal::{PETAL_REGISTRY, Petal, PetalEntry};
use linkme::distributed_slice;
use llama_cpp_2::llama_backend::LlamaBackend;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

pub fn bootstrap_llama_cpp() -> Petal<LlamaCppContext> {
    let context = LlamaCppContext {
        backend: Arc::new(LlamaBackend::init().expect("llama.cpp backend initialization failure")),
        active_sessions: Arc::new(Mutex::new(HashMap::new())),
        current_model_name: Arc::new(Mutex::new(None)),
    };
    let metadata = metadata::metadata();

    let mut plugin = Petal::new("llama-cpp", metadata, context);
    register_events(&mut plugin);

    plugin
}

#[distributed_slice(PETAL_REGISTRY)]
static LLAMA_CPP_ENTRY: PetalEntry = PetalEntry {
    name: "llama-cpp",
    create_petal: || Box::new(bootstrap_llama_cpp()),
    create_cli: || Box::new(LlamaCppCli),
};
