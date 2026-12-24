use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prompt {
    pub role: String,
    pub message: String,
    pub reasoning_effort: String,
    #[serde(default = "default_stream_false")]
    pub stream: bool,
}

fn default_stream_false() -> bool {
    false
}
