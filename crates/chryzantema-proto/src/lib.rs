#[cfg(any(feature = "chat-metadata", feature = "chat-message"))]
mod chat_metadata;

#[cfg(feature = "communication")]
mod communication;

#[cfg(feature = "event")]
mod event;

#[cfg(feature = "model-metadata")]
mod model_metadata;

#[cfg(feature = "petal-metadata")]
pub mod petal_metadata;

#[cfg(feature = "tool-filtering")]
mod tool_filtering;

#[cfg(feature = "petal-config")]
mod petal_config;

#[cfg(feature = "prompt")]
mod prompt;

#[cfg(feature = "chat-metadata")]
pub use chat_metadata::{ChatEntry, ChatListItem, ChatMetadata};

#[cfg(feature = "chat-message")]
pub use chat_metadata::ChatMessage;

#[cfg(feature = "communication")]
pub use communication::{receive_event, send_event};

#[cfg(feature = "event")]
pub use event::Event;

#[cfg(feature = "model-metadata")]
pub use model_metadata::{
    ApiType, LlamaParameters, ModelContext, ModelEntry, ModelMetadata, ModelParameters,
    OpenAiModelParameters, ToolCallFormat, ToolCallKind,
};
#[cfg(feature = "petal-config")]
pub use petal_config::{ConfigValue, PetalConfig, ResolvedConfig};

#[cfg(feature = "tool-filtering")]
pub use tool_filtering::{ToolDecision, ToolSettings, is_tool_in_list, matches_tool_pattern};

#[cfg(feature = "petal-metadata")]
pub use petal_metadata::{EventDescription, ParametersSchema, PetalMetadata, PropertyDescription};

#[cfg(feature = "prompt")]
pub use prompt::Prompt;
