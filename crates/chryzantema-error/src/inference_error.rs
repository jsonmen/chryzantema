use std::error::Error as StdError;
use thiserror::Error;

use crate::CommunicationError;

#[derive(Error, Debug)]
pub enum InferenceError {
    // --- 1. Configuration & IPC / Client Errors ---
    #[error(
        "Invalid or inaccessible configuration: {message}{}",
        .path.as_ref().map(|p| format!(" (path: {p})")).unwrap_or_default()
    )]
    Config {
        message: String,
        path: Option<String>,
    },

    #[error("Failed to initialize HDK client '{client_name}': {reason}")]
    ClientInit { client_name: String, reason: String },

    #[error("HDK client event dispatch or receive failed while {operation}: {reason}")]
    ClientDispatch { operation: String, reason: String },

    #[error("Failed to fetch available tools from tool manager: {reason}")]
    ToolListing { reason: String },

    #[error("Failed to process tool approval prompt: {reason}")]
    ApprovalRequest { reason: String },

    #[error("IPC stream I/O error: {0}")]
    IpcIo(#[from] std::io::Error),

    // --- 2. Templating & Rendering Errors ---
    #[error("Chat template error in Minijinja: {0}")]
    Template(#[from] minijinja::Error),

    #[error("Failed to render chat template '{template_name}': {reason}")]
    TemplateRender {
        template_name: String,
        reason: String,
    },

    // --- 3. Regex & Tool Call Parsing Errors ---
    #[error("Invalid regular expression in tool parser: {0}")]
    Regex(#[from] regex::Error),

    #[error(
        "Failed to parse tool call ({reason}):\n--- Model Output ---\n{input}\n--------------------"
    )]
    ToolParse { input: String, reason: String },

    #[error("Invalid tool name '{name}': expected '<petal_name>::<event_name>'")]
    InvalidToolName { name: String },

    #[error("Invalid JSON in {context} ({source}):\n--- Payload ---\n{input}\n---------------")]
    InvalidJson {
        context: &'static str,
        input: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("Invalid tool arguments type: expected {expected}, got {got}")]
    InvalidArgumentsType { expected: String, got: String },

    #[error("Missing required '{field}' field in tool call payload")]
    MissingToolField { field: &'static str },

    // --- 4. Model & Session Management Errors ---
    #[error("Failed to load GGUF model '{path}': {err}")]
    ModelLoad { path: String, err: String },

    #[error("No model is currently loaded in the active session")]
    NoActiveModel,

    #[error("Model session '{0}' does not exist")]
    SessionNotFound(String),

    #[error("Context '{context}' does not exist in model session '{session}'")]
    ContextNotFound { session: String, context: String },

    #[error("Synchronization lock poisoned: {0}")]
    MutexPoisoned(String),

    // --- 5. Inference, Tokenization & Execution Errors ---
    #[error(
        "Failed to tokenize prompt ({reason}){}",
        .input_preview.as_ref().map(|p| format!("\n--- Input Preview ---\n{p}\n---------------------")).unwrap_or_default()
    )]
    Tokenization {
        input_preview: Option<String>,
        reason: String,
    },

    #[error("Failed to append token to batch: {0}")]
    BatchAddition(String),

    #[error("Context evaluation failed during decoding: {0}")]
    Decoding(String),

    #[error("Context window limit reached: current position ({n_past}) >= context size ({n_ctx})")]
    ContextWindowExceeded { n_past: i32, n_ctx: i32 },

    #[error("Token sampling failed: {0}")]
    Sampling(String),

    #[error("IPC communication error: {0}")]
    Communication(#[from] CommunicationError),

    // --- 6. Tool Execution Errors ---
    #[error(
        "Tool '{function_name}' failed: {message}{}",
        .source.as_ref().map(|s| format!("\nCaused by: {s}")).unwrap_or_default()
    )]
    ToolExecution {
        function_name: String,
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    // --- 7. Fallback / Custom Errors ---
    #[error("{0}")]
    Custom(String),
}

impl InferenceError {
    pub fn config(message: impl ToString, path: Option<impl ToString>) -> Self {
        Self::Config {
            message: message.to_string(),
            path: path.map(|p| p.to_string()),
        }
    }

    pub fn client_init(client_name: impl ToString, reason: impl ToString) -> Self {
        Self::ClientInit {
            client_name: client_name.to_string(),
            reason: reason.to_string(),
        }
    }

    pub fn client_dispatch(operation: impl ToString, reason: impl ToString) -> Self {
        Self::ClientDispatch {
            operation: operation.to_string(),
            reason: reason.to_string(),
        }
    }

    pub fn tool_listing(reason: impl ToString) -> Self {
        Self::ToolListing {
            reason: reason.to_string(),
        }
    }

    pub fn approval_request(reason: impl ToString) -> Self {
        Self::ApprovalRequest {
            reason: reason.to_string(),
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

    pub fn invalid_tool_name(name: impl ToString) -> Self {
        Self::InvalidToolName {
            name: name.to_string(),
        }
    }

    pub fn invalid_json(
        context: &'static str,
        input: impl ToString,
        source: serde_json::Error,
    ) -> Self {
        Self::InvalidJson {
            context,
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

impl From<serde_json::Error> for InferenceError {
    fn from(source: serde_json::Error) -> Self {
        Self::InvalidJson {
            context: "payload",
            input: "<unavailable>".to_string(),
            source,
        }
    }
}
