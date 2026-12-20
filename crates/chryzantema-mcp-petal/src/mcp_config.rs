use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize, Clone)]
pub struct McpConfig {
    #[serde(rename = "mcpServers", default)]
    pub mcp_servers: HashMap<String, ServerEntry>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(untagged)]
pub enum ServerEntry {
    Remote(RemoteServer),
    Stdio(StdioServer),
}

#[derive(Debug, Deserialize, Clone)]
pub struct StdioServer {
    #[serde(rename = "type", alias = "transport", default = "default_stdio")]
    pub kind: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub cwd: Option<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Deserialize, Clone)]
pub struct RemoteServer {
    #[serde(rename = "type", alias = "transport")]
    pub kind: Option<String>,
    pub url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub disabled: bool,
}

fn default_stdio() -> String {
    "stdio".to_string()
}
