mod mcp_config;
mod utils;

use async_trait::async_trait;
use chryzantema_config::CORE_VERSION;
use chryzantema_error::ChryzantemaError;
use chryzantema_proto::{PetalConfig, PetalMetadata, ResolvedConfig};
use chryzantema_traits::DynamicPetal;
use chryzantema_types::Types;
pub use mcp_config::{McpConfig, RemoteServer, ServerEntry, StdioServer};
use rmcp::{
    ServiceExt,
    model::{
        CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation, ProtocolVersion,
    },
    service::{RoleClient, RunningService},
    transport::{
        StreamableHttpClientTransport, TokioChildProcess,
        streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::process::Command;
use utils::extract_tool_text;
pub use utils::{
    expand_env_vars, fetch_mcp_servers, petal_metadata_from_tools, resolve_servers_env,
};

pub struct McpPetal {
    pub name: String,
    pub entry: ServerEntry,
    service: Arc<RunningService<RoleClient, ClientConfig>>,
    metadata: PetalMetadata,
}

impl McpPetal {
    /// Connects to a stdio or remote MCP server, fetches its tools, and builds `PetalMetadata`.
    pub async fn run_server(
        name: &str,
        mut server_entry: ServerEntry,
    ) -> Result<Self, ChryzantemaError> {
        match &mut server_entry {
            ServerEntry::Stdio(stdio) => {
                if stdio.disabled {
                    return Err(ChryzantemaError::Custom(format!(
                        "MCP server '{name}' is disabled"
                    )));
                }
                stdio.command = expand_env_vars(&stdio.command, name, "command")?;
                for arg in &mut stdio.args {
                    *arg = expand_env_vars(arg, name, "args")?;
                }
                if let Some(dir) = &mut stdio.cwd {
                    *dir = expand_env_vars(dir, name, "cwd")?;
                }
                for (k, v) in &mut stdio.env {
                    *v = expand_env_vars(v, name, &format!("env.{k}"))?;
                }
            }
            ServerEntry::Remote(remote) => {
                if remote.disabled {
                    return Err(ChryzantemaError::Custom(format!(
                        "MCP server '{name}' is disabled"
                    )));
                }
                remote.url = expand_env_vars(&remote.url, name, "url")?;
                for (k, v) in &mut remote.headers {
                    *v = expand_env_vars(v, name, &format!("headers.{k}"))?;
                }
            }
        }

        let service = Self::connect_service(name, &server_entry).await?;
        let tools = service.list_all_tools().await.map_err(|e| {
            ChryzantemaError::Custom(format!("Failed to list MCP tools for '{name}': {e}"))
        })?;

        let metadata = petal_metadata_from_tools(name, &tools)?;

        Ok(Self {
            name: name.to_string(),
            entry: server_entry,
            service: Arc::new(service),
            metadata,
        })
    }

    async fn connect_service(
        name: &str,
        server_entry: &ServerEntry,
    ) -> Result<RunningService<RoleClient, ClientConfig>, ChryzantemaError> {
        let config = ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new(name, CORE_VERSION),
        )
        .with_protocol_version(ProtocolVersion::V_2026_07_28);

        match server_entry {
            ServerEntry::Stdio(stdio) => {
                let mut cmd = Command::new(&stdio.command);
                cmd.args(&stdio.args).envs(&stdio.env);
                if let Some(cwd) = &stdio.cwd {
                    cmd.current_dir(cwd);
                }

                let transport = TokioChildProcess::new(cmd)?;
                let service = config.serve(transport).await?;
                Ok(service)
            }
            ServerEntry::Remote(remote) => {
                if let Some(kind) = remote.kind.as_deref() {
                    match kind.to_ascii_lowercase().as_str() {
                        "http" | "streamable-http" | "streamable_http" => {}
                        other => {
                            return Err(ChryzantemaError::Custom(format!(
                                "Unsupported remote MCP transport '{other}' for server '{name}'"
                            )));
                        }
                    }
                }

                let mut transport_config =
                    StreamableHttpClientTransportConfig::with_uri(remote.url.as_str());

                if !remote.headers.is_empty() {
                    let mut headers_map = HashMap::with_capacity(remote.headers.len());
                    for (k, v) in &remote.headers {
                        let name =
                            http::header::HeaderName::from_bytes(k.as_bytes()).map_err(|e| {
                                ChryzantemaError::Custom(format!(
                                    "Invalid HTTP header name '{k}' for MCP server '{name}': {e}"
                                ))
                            })?;
                        let val = http::header::HeaderValue::from_str(v).map_err(|e| {
                            ChryzantemaError::Custom(format!(
                                "Invalid HTTP header value for '{k}' on MCP server '{name}': {e}"
                            ))
                        })?;
                        headers_map.insert(name, val);
                    }
                    transport_config.custom_headers = headers_map;
                }

                let transport = StreamableHttpClientTransport::from_config(transport_config);
                let service = config.serve(transport).await?;
                Ok(service)
            }
        }
    }
}

#[async_trait]
impl DynamicPetal for McpPetal {
    fn name(&self) -> &str {
        &self.name
    }

    /// Dispatches an event by calling the matching MCP tool on the running child process.
    async fn dispatch_event(
        &self,
        event_name: &str,
        payload: Types,
    ) -> Result<Types, ChryzantemaError> {
        if !self.metadata.events.contains_key(event_name) {
            return Err(ChryzantemaError::EventNotFound {
                petal_name: self.name.clone(),
                event_name: event_name.to_string(),
            });
        }

        let arguments: Option<Map<String, Value>> = match payload {
            Types::Trigger | Types::Success => Some(Map::new()),
            Types::Value(Value::Object(map)) => Some(map),
            Types::Value(Value::Null) => Some(Map::new()),
            Types::Value(other) => {
                let mut map = Map::new();
                map.insert("input".to_string(), other);
                Some(map)
            }
            Types::Error(err_msg) => {
                return Err(ChryzantemaError::Custom(format!(
                    "Received error payload for event '{event_name}' on petal '{}': {err_msg}",
                    self.name
                )));
            }
        };

        let mut params = CallToolRequestParams::new(event_name.to_string());
        if let Some(args) = arguments {
            params = params.with_arguments(args);
        }

        let result = self.service.call_tool(params).await.map_err(|e| {
            ChryzantemaError::Custom(format!(
                "MCP tool call '{event_name}' failed on petal '{}': {e}",
                self.name
            ))
        })?;

        if result.is_error.unwrap_or(false) {
            let err_text = extract_tool_text(&result.content);
            return Ok(Types::Error(if err_text.is_empty() {
                format!("MCP tool '{event_name}' returned an error")
            } else {
                err_text
            }));
        }

        if let Some(structured) = result.structured_content {
            return Ok(Types::Value(structured));
        }

        let combined_text = extract_tool_text(&result.content);
        if combined_text.is_empty() {
            return Ok(Types::Success);
        }

        // Return parsed JSON if the tool responded with a JSON string, otherwise raw text
        match serde_json::from_str::<Value>(&combined_text) {
            Ok(json_val) => Ok(Types::Value(json_val)),
            Err(_) => Ok(Types::Value(Value::String(combined_text))),
        }
    }

    async fn metadata(&self) -> Result<PetalMetadata, ChryzantemaError> {
        Ok(self.metadata.clone())
    }

    async fn config(&self) -> Result<Option<PetalConfig>, ChryzantemaError> {
        Ok(None)
    }

    async fn apply_config(
        &mut self,
        _config: Option<ResolvedConfig>,
    ) -> Result<(), ChryzantemaError> {
        Ok(())
    }
}
