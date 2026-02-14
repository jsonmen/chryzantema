use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Types {
    Message(String),
    ErrorMessage(String),
}
