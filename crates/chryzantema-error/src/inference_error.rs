use crate::CommunicationError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum InferenceError {
    // --- 1. Configuration & IPC Errors ---
    #[error("Server configuration missing or inaccessible: {0}")]
    Config(String),

    #[error("Unix stream IPC communication I/O error: {0}")]
    IpcIo(#[from] std::io::Error),

    // --- 2. Templating & Rendering Errors ---
    #[error("Minijinja template compilation or execution error: {0}")]
    Template(#[from] minijinja::Error),

    #[error("Failed to render prompt/chat template: {0}")]
    TemplateRender(String),

    // --- 3. Regex & Parsing Errors ---
    #[error("Regular expression compilation error: {0}")]
    Regex(#[from] regex::Error),

    #[error("Failed to parse tool call response: {0}")]
    ToolParse(String),

    #[error("Malformed JSON payload in tool call or arguments: {0}")]
    InvalidJson(#[from] serde_json::Error),

    #[error("Expected JSON object for tool arguments, got: {0}")]
    InvalidArgumentsType(String),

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

    #[error("Context session '{0}' not found in active model session")]
    ContextNotFound(String),

    #[error("Concurrency synchronization error (mutex poisoned): {0}")]
    MutexPoisoned(String),

    // --- 5. Inference, Tokenization & Execution Errors ---
    #[error("Prompt tokenization failed: {0}")]
    Tokenization(String),

    #[error("Failed to add token to LlamaBatch: {0}")]
    BatchAddition(String),

    #[error("LLM context decoding failed (KV cache error): {0}")]
    Decoding(String),

    #[error("Context window exceeded: n_past ({n_past}) reached or exceeded n_ctx ({n_ctx})")]
    ContextWindowExceeded { n_past: i32, n_ctx: i32 },

    #[error("Sampling or decoding error: {0}")]
    Sampling(String),

    #[error("{0}")]
    ComunicationError(#[from] CommunicationError),

    // --- 6. Tool Execution Errors ---
    #[error("Tool execution failed for '{function_name}': {message}")]
    ToolExecution {
        function_name: String,
        message: String,
    },
}
