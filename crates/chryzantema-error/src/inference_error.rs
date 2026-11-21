use std::error::Error as StdError;
use thiserror::Error;

use crate::CommunicationError;

#[derive(Error, Debug)]
pub enum InferenceError {
    // --- 1. Configuration & IPC Errors ---
    #[error(
        "Server configuration missing or inaccessible: {message}{}",
        .path.as_ref().map(|p| format!(" (path: {})", p)).unwrap_or_default()
    )]
    Config {
        message: String,
        path: Option<String>,
    },

    #[error("Unix stream IPC communication I/O error: {0}")]
    IpcIo(#[from] std::io::Error),

    // --- 2. Templating & Rendering Errors ---
    #[error("Minijinja template compilation or execution error: {0}")]
    Template(#[from] minijinja::Error),

    #[error("Failed to render prompt/chat template '{template_name}': {reason}")]
    TemplateRender {
        template_name: String,
        reason: String,
    },

    // --- 3. Regex & Parsing Errors ---
    #[error("Regular expression compilation error: {0}")]
    Regex(#[from] regex::Error),

    #[error(
        "Failed to parse tool call response:\n--- Response ---\n{input}\n---------------\nReason: {reason}"
    )]
    ToolParse { input: String, reason: String },

    #[error("Failed to parse JSON payload ({source}):\n--- Payload ---\n{input}\n---------------")]
    InvalidJson {
        input: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("Expected JSON object for tool arguments, got: {got} (expected: {expected})")]
    InvalidArgumentsType { expected: String, got: String },

    #[error("Missing required field '{field}' in tool call envelope")]
    MissingToolField { field: &'static str },

    // --- 4. Model & Session Management Errors ---
    #[error("Failed to load GGUF model from path '{path}': {source}")]
    ModelLoad {
        path: String,
        #[source]
        source: llama_cpp_2::LlamaModelLoadError,
    },

    #[error("No active model loaded in session")]
    NoActiveModel,

    #[error("Model session '{0}' not found")]
    SessionNotFound(String),

    #[error("Context session '{context}' not found in active model session '{session}'")]
    ContextNotFound { session: String, context: String },

    #[error("Concurrency synchronization error (mutex poisoned): {0}")]
    MutexPoisoned(String),

    // --- 5. Inference, Tokenization & Execution Errors ---
    #[error(
        "Prompt tokenization failed: {reason}{}",
        .input_preview.as_ref().map(|p| format!("\n--- Input Preview ---\n{}\n-------------------", p)).unwrap_or_default()
    )]
    Tokenization {
        input_preview: Option<String>,
        reason: String,
    },

    #[error("Failed to add token to LlamaBatch: {0}")]
    BatchAddition(String),

    #[error("LLM context decoding failed (KV cache error): {0}")]
    Decoding(String),

    #[error("Context window exceeded: n_past ({n_past}) reached or exceeded n_ctx ({n_ctx})")]
    ContextWindowExceeded { n_past: i32, n_ctx: i32 },

    #[error("Sampling or decoding error: {0}")]
    Sampling(String),

    #[error("Communication error: {0}")]
    Communication(#[from] CommunicationError),

    // --- 6. Tool Execution Errors ---
    #[error(
        "Tool execution failed for '{function_name}': {message}{}",
        .source.as_ref().map(|s| format!("\nCaused by: {}", s)).unwrap_or_default()
    )]
    ToolExecution {
        function_name: String,
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    // --- 7. Custom / Fallback Errors ---
    #[error("Custom inference error: {0}")]
    Custom(String),
}

impl InferenceError {
    pub fn config(message: impl ToString, path: Option<impl ToString>) -> Self {
        Self::Config {
            message: message.to_string(),
            path: path.map(|p| p.to_string()),
        }
    }

    pub fn template_render(template_name: impl ToString, reason: impl ToString) -> Self {
        Self::TemplateRender {
            template_name: template_name.to_string(),
            reason: reason.to_string(),
        }
    }

    pub fn tool_parse(input: impl ToString, reason: impl ToString) -> Self {
        Self::ToolParse {
            input: input.to_string(),
            reason: reason.to_string(),
        }
    }

    pub fn invalid_json(input: impl ToString, source: serde_json::Error) -> Self {
        Self::InvalidJson {
            input: input.to_string(),
            source,
        }
    }

    pub fn invalid_arguments_type(expected: impl ToString, got: impl ToString) -> Self {
        Self::InvalidArgumentsType {
            expected: expected.to_string(),
            got: got.to_string(),
        }
    }

    pub fn context_not_found(session: impl ToString, context: impl ToString) -> Self {
        Self::ContextNotFound {
            session: session.to_string(),
            context: context.to_string(),
        }
    }

    pub fn tokenization(reason: impl ToString, input_preview: Option<impl ToString>) -> Self {
        Self::Tokenization {
            input_preview: input_preview.map(|p| p.to_string()),
            reason: reason.to_string(),
        }
    }

    pub fn tool_execution(
        function_name: impl ToString,
        message: impl ToString,
        source: Option<Box<dyn StdError + Send + Sync>>,
    ) -> Self {
        Self::ToolExecution {
            function_name: function_name.to_string(),
            message: message.to_string(),
            source,
        }
    }

    pub fn custom(message: impl ToString) -> Self {
        Self::Custom(message.to_string())
    }
}

// Maintains backward compatibility for the `?` operator with serde_json::Error,
// while still conforming to the new, more detailed variant structure.
impl From<serde_json::Error> for InferenceError {
    fn from(source: serde_json::Error) -> Self {
        Self::InvalidJson {
            input: "<unknown payload>".to_string(),
            source,
        }
    }
}
