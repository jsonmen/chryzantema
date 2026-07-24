use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct ChatMsg {
    pub role: String,
    pub message: String,
}
#[derive(Serialize, Deserialize)]
pub struct ChatMeta {
    pub title: String,
    pub creation_date: String,
    pub last_message_date: String,
    pub messages: Vec<ChatMsg>,
}
