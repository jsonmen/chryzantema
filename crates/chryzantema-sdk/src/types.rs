use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Types {
    Message(String), 
    ErrorMessage(String),
    ChatMessage {
        role: String,
        message: String,
    },
}
