use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prompt {
    pub role: String,
    pub message: String,
    #[serde(default = "default_stream_true")]
    pub stream: bool,
}

fn default_stream_true() -> bool {
    true
}
