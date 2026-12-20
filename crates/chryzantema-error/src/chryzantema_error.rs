use crate::{CommunicationError, InferenceError, PetalError};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ChryzantemaError {
    #[error("Plugin error in '{petal_name}' during event '{event_name}': {source}")]
    Petal {
        petal_name: String,
        event_name: String,
        #[source]
        source: PetalError,
    },

    #[error("Inference error in '{petal_name}' during event '{event_name}': {source}")]
    Inference {
        petal_name: String,
        event_name: String,
        #[source]
        source: InferenceError,
    },

    #[error("{0}")]
    Communication(#[from] CommunicationError),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("No event named '{event_name}' exists for petal '{petal_name}'")]
    EventNotFound {
        petal_name: String,
        event_name: String,
    },

    #[error("Requested petal '{petal_name}' is not registered or not found")]
    PetalNotFound { petal_name: String },

    #[error(
        "Response channel for '{event_name}' on petal '{petal_name}' was closed before a response could be received"
    )]
    ResponseChannelClosed {
        petal_name: String,
        event_name: String,
    },

    #[error(
        "Failed to serialize payload for '{event_name}' event in petal '{petal_name}': {source}"
    )]
    Serialization {
        petal_name: String,
        event_name: String,
        #[source]
        source: serde_json::Error,
    },

    #[error(
        "Failed to deserialize payload for '{event_name}' event in petal '{petal_name}'. Payload snippet: '{input}': {source}"
    )]
    Deserialization {
        input: String,
        petal_name: String,
        event_name: String,
        #[source]
        source: serde_json::Error,
    },

    #[error(
        "Tokio task for '{event_name}' on petal '{petal_name}' panicked or was cancelled: {source}"
    )]
    TaskJoinFailed {
        petal_name: String,
        event_name: String,
        #[source]
        source: tokio::task::JoinError,
    },

    #[error("Extism plugin execution failed for '{event_name}' in petal '{petal_name}': {source}")]
    ExtismExecution {
        petal_name: String,
        event_name: String,
        #[source]
        source: extism::Error,
    },

    #[error("Failed to create WASM petal '{petal_name}': {source}")]
    WasmPetalCreation {
        petal_name: String,
        #[source]
        source: extism::Error,
    },

    #[error("Mutex for petal '{petal_name}' was poisoned")]
    MutexPoisoned { petal_name: String },

    #[error("External MCP server initialization error: {0}")]
    McpServerInitializationError(#[from] rmcp::service::ClientInitializeError),

    #[error("Config intialization error: {0}")]
    ConfigInit(#[from] config::ConfigError),

    #[error("{0}")]
    Custom(String),
}

impl ChryzantemaError {
    pub fn serialization<T: std::fmt::Debug>(
        _value: &T,
        petal_name: &str,
        event_name: &str,
        source: serde_json::Error,
    ) -> Self {
        Self::Serialization {
            petal_name: petal_name.to_string(),
            event_name: event_name.to_string(),
            source,
        }
    }

    pub fn deserialization(
        input: &str,
        petal_name: &str,
        event_name: &str,
        source: serde_json::Error,
    ) -> Self {
        // Truncate input to avoid massive error messages in logs
        let truncated_input = if input.len() > 200 {
            format!("{}...", &input[..200])
        } else {
            input.to_string()
        };

        Self::Deserialization {
            input: truncated_input,
            petal_name: petal_name.to_string(),
            event_name: event_name.to_string(),
            source,
        }
    }

    pub fn extism_execution(petal_name: &str, event_name: &str, source: extism::Error) -> Self {
        Self::ExtismExecution {
            petal_name: petal_name.to_string(),
            event_name: event_name.to_string(),
            source,
        }
    }

    pub fn mutex_poisoned(petal_name: &str) -> Self {
        Self::MutexPoisoned {
            petal_name: petal_name.to_string(),
        }
    }

    pub fn wasm_petal_creation(petal_name: &str, source: extism::Error) -> Self {
        Self::WasmPetalCreation {
            petal_name: petal_name.to_string(),
            source,
        }
    }
    pub fn custom(msg: &str) -> Self {
        Self::Custom(msg.to_string())
    }
}
