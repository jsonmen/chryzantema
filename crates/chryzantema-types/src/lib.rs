use extism_pdk::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, ToBytes, FromBytes)]
#[encoding(Json)]
pub enum Types {
    Trigger,
    Success,
    Message(String),
    ErrorMessage(String),
    ChatMessage { role: String, message: String },
    Custom(Value),
}
