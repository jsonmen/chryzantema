use chryzantema_config::{ClientConfig, public_server_config};
use chryzantema_error::InferenceError;
use chryzantema_hdk::{Client, ReceivedEvent};
use chryzantema_proto::ChatMessage;
use chryzantema_sem::request_approval;
use chryzantema_types::Types;
use serde_json::{Value, json};
use tokio::sync::Mutex;

pub struct OpenAiContextManager {
    pub system_prompt: String,
    pub history: Vec<ChatMessage>,
    pub tools: Vec<Value>,
    pub tool_allowlist: Option<Vec<String>>,
    pub tool_blocklist: Option<Vec<String>>,
    hdk_client: Mutex<Client>,
}

impl OpenAiContextManager {
    pub async fn new(
        context_name: impl Into<String>,
        client_config: ClientConfig,
        system_prompt: String,
        tool_allowlist: Option<Vec<String>>,
        tool_blocklist: Option<Vec<String>>,
    ) -> Result<Self, InferenceError> {
        let context_name = context_name.into();
        let psc = public_server_config().ok_or_else(|| {
            InferenceError::config("Public server configuration is unavailable", None::<String>)
        })?;

        let mut client = Client::new(&context_name, client_config)
            .map_err(|e| InferenceError::client_init(&context_name, e.to_string()))?;

        client
            .connect(&psc.socket_path)
            .await
            .map_err(|e| InferenceError::client_init(&context_name, e.to_string()))?;

        let mut history = Vec::new();
        if !system_prompt.is_empty() {
            history.push(ChatMessage {
                role: "system".to_string(),
                message: system_prompt.clone(),
            });
        }

        Ok(Self {
            system_prompt,
            history,
            tools: Vec::new(),
            tool_allowlist,
            tool_blocklist,
            hdk_client: Mutex::new(client),
        })
    }

    pub async fn init_tools(&mut self) -> Result<(), InferenceError> {
        let payload = {
            let client = self.hdk_client.lock().await;
            let event_id = client
                .send_event("chryzantema-pm", "list_tools_full", Types::Trigger)
                .await
                .map_err(|e| InferenceError::tool_listing(e.to_string()))?;

            client
                .receive_regular(event_id)
                .await
                .map_err(|e| InferenceError::tool_listing(e.to_string()))?
        };

        let all_tools: Vec<(Option<String>, Value)> = match payload {
            Types::Value(Value::Array(arr)) => arr
                .into_iter()
                .map(|tool| (Self::extract_tool_name(&tool), tool))
                .collect(),
            Types::Error(err) => return Err(InferenceError::tool_listing(err.to_string())),
            _ => Vec::new(),
        };

        self.tools = match (&self.tool_allowlist, &self.tool_blocklist) {
            (Some(allow), _) => all_tools
                .into_iter()
                .filter(|(name, _)| {
                    name.as_deref()
                        .is_some_and(|n| allow.iter().any(|pat| Self::tool_matches(n, pat)))
                })
                .map(|(_, tool)| tool)
                .collect(),
            (None, Some(block)) => all_tools
                .into_iter()
                .filter(|(name, _)| {
                    !name
                        .as_deref()
                        .is_some_and(|n| block.iter().any(|pat| Self::tool_matches(n, pat)))
                })
                .map(|(_, tool)| tool)
                .collect(),
            (None, None) => all_tools.into_iter().map(|(_, tool)| tool).collect(),
        };

        Ok(())
    }

    fn extract_tool_name(tool: &Value) -> Option<String> {
        tool.get("function")?
            .get("name")?
            .as_str()
            .map(String::from)
    }

    fn tool_matches(tool_name: &str, pattern: &str) -> bool {
        if tool_name == pattern {
            return true;
        }
        !pattern.contains("::")
            && tool_name
                .strip_prefix(pattern)
                .is_some_and(|rest| rest.starts_with("::"))
    }

    pub fn push_message(&mut self, role: impl Into<String>, message: impl Into<String>) {
        self.history.push(ChatMessage {
            role: role.into(),
            message: message.into(),
        });
    }

    pub fn set_history(&mut self, messages: Vec<ChatMessage>) {
        self.history = messages;
        if !self.system_prompt.is_empty() && !self.history.iter().any(|m| m.role == "system") {
            self.history.insert(
                0,
                ChatMessage {
                    role: "system".to_string(),
                    message: self.system_prompt.clone(),
                },
            );
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        if !self.system_prompt.is_empty() {
            self.history.push(ChatMessage {
                role: "system".to_string(),
                message: self.system_prompt.clone(),
            });
        }
    }

    pub fn get_history(&self) -> &[ChatMessage] {
        &self.history
    }

    pub fn to_openai_messages(&self) -> Vec<Value> {
        self.history
            .iter()
            .map(|m| {
                json!({
                    "role": m.role,
                    "content": m.message,
                })
            })
            .collect()
    }

    /// Executes a tool `<petal>::<event>` via `hdk::Client`, redirects approval prompts,
    /// and always collects streams into a `Vec` before returning the resulting string.
    pub async fn call_tool(
        &self,
        function_name: &str,
        arguments_json: &str,
    ) -> Result<String, InferenceError> {
        let (petal_name, event_name) = function_name
            .split_once("::")
            .ok_or_else(|| InferenceError::invalid_tool_name(function_name))?;

        let args_value: Value = if arguments_json.trim().is_empty() {
            Value::Object(serde_json::Map::new())
        } else {
            serde_json::from_str(arguments_json)
                .map_err(|e| InferenceError::invalid_json("tool arguments", arguments_json, e))?
        };

        let client = self.hdk_client.lock().await;

        let event_id = client
            .send_event(petal_name, event_name, Types::Value(args_value))
            .await
            .map_err(|e| {
                InferenceError::client_dispatch(
                    format!("sending event '{petal_name}::{event_name}'"),
                    e.to_string(),
                )
            })?;

        loop {
            match client.receive_event(event_id).await.map_err(|e| {
                InferenceError::client_dispatch(
                    format!("receiving response for '{petal_name}::{event_name}'"),
                    e.to_string(),
                )
            })? {
                ReceivedEvent::Regular(payload) => {
                    return Ok(Self::format_regular_payload(payload));
                }
                ReceivedEvent::Approval { id, message } => {
                    let approved = request_approval(message)
                        .await
                        .map_err(|e| InferenceError::approval_request(e.to_string()))?;

                    client.respond_approval(id, approved).await.map_err(|e| {
                        InferenceError::client_dispatch(
                            format!("sending approval response for request {id}"),
                            e.to_string(),
                        )
                    })?;
                }
                ReceivedEvent::Stream(stream_id) => {
                    let collected: Vec<Types> =
                        client.collect_stream_vec(stream_id).await.map_err(|e| {
                            InferenceError::client_dispatch(
                                format!("collecting stream for '{petal_name}::{event_name}'"),
                                e.to_string(),
                            )
                        })?;

                    let items: Vec<Value> = collected
                        .into_iter()
                        .map(|item| match item {
                            Types::Value(v) => v,
                            Types::Error(e) => json!({ "error": e }),
                            other => json!(format!("{other:?}")),
                        })
                        .collect();

                    return Ok(Value::Array(items).to_string());
                }
            }
        }
    }

    fn format_regular_payload(payload: Types) -> String {
        match payload {
            Types::Error(err) => format!("Tool error: {err}"),
            Types::Value(Value::String(s)) => s,
            Types::Value(val) => val.to_string(),
            _ => "Tool executed successfully.".to_string(),
        }
    }
}
