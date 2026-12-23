use chryzantema_config::{ClientConfig, public_server_config};
use chryzantema_error::InferenceError;
use chryzantema_hdk::{Client, ReceivedEvent};
use chryzantema_proto::{ChatMessage, ToolDecision, ToolSettings, is_tool_in_list};
use chryzantema_sem::request_approval;
use chryzantema_types::Types;
use minijinja::{Environment, context};
use regex::Regex;
use serde_json::Map;
use tokio::runtime::Handle;
use tracing::warn;

pub struct ContextManager<'a> {
    template_environment: Environment<'a>,
    system_prompt: String,
    history: Vec<ChatMessage>,
    client: Client,
    tools: Vec<String>,
    function_regex: Option<Regex>,
    parameter_regex: Option<Regex>,
    tool_settings: ToolSettings,
    petal_event_delimiter: String,
}

impl<'a> ContextManager<'a> {
    pub async fn new(
        client_name: &str,
        config: ClientConfig,
        system_prompt: String,
        chat_template: String,
        function_regex: Option<String>,
        parameter_regex: Option<String>,
        tool_settings: ToolSettings,
    ) -> Result<Self, InferenceError> {
        let psc = public_server_config().ok_or_else(|| {
            InferenceError::config("Public server configuration is unavailable", None::<String>)
        })?;

        let mut client = Client::new(client_name, config)
            .map_err(|e| InferenceError::client_init(client_name, e.to_string()))?;
        client
            .connect(&psc.socket_path)
            .await
            .map_err(|e| InferenceError::client_init(client_name, e.to_string()))?;

        let mut template_environment = Environment::new();
        template_environment
            .add_template_owned(String::from("chat"), chat_template)
            .map_err(|e| InferenceError::template_render("chat", e.to_string()))?;

        Ok(Self {
            template_environment,
            system_prompt,
            history: Vec::new(),
            client,
            tools: Vec::new(),
            function_regex: function_regex.as_deref().map(Regex::new).transpose()?,
            parameter_regex: parameter_regex.as_deref().map(Regex::new).transpose()?,
            tool_settings,
            petal_event_delimiter: psc.petal_event_delimiter.clone(),
        })
    }

    fn warn_unknown_patterns(
        list_name: &str,
        patterns: Option<&Vec<String>>,
        known_tools: &[String],
        petal_event_delimiter: &str,
    ) {
        let Some(entries) = patterns else {
            return;
        };

        for pattern in entries {
            let matched = known_tools.iter().any(|tool| {
                is_tool_in_list(tool, std::slice::from_ref(pattern), petal_event_delimiter)
            });
            if !matched {
                warn!(
                    list = list_name,
                    pattern = %pattern,
                    "Tool or petal pattern not found in available tools; skipping"
                );
            }
        }
    }

    pub async fn init_tools(&mut self) -> Result<(), InferenceError> {
        let event_id = self
            .client
            .send_event("chryzantema-pm", "list_tools_full", Types::Trigger)
            .await
            .map_err(|e| InferenceError::tool_listing(e.to_string()))?;

        let payload = self
            .client
            .receive_regular(event_id)
            .await
            .map_err(|e| InferenceError::tool_listing(e.to_string()))?;

        let all_tools: Vec<(Option<String>, String)> = match payload {
            Types::Value(value) => match value.as_array() {
                Some(arr) => arr
                    .iter()
                    .map(|tool| {
                        let name = Self::tool_name(tool);
                        (name, tool.to_string())
                    })
                    .collect(),
                None => Vec::new(),
            },
            Types::Error(err) => return Err(InferenceError::tool_listing(err.to_string())),
            _ => Vec::new(),
        };

        let known_tool_names: Vec<String> = all_tools
            .iter()
            .filter_map(|(name, _)| name.clone())
            .collect();

        for (list_name, list) in [
            ("tool_allowlist", self.tool_settings.tool_allowlist.as_ref()),
            ("tool_blocklist", self.tool_settings.tool_blocklist.as_ref()),
            ("allow_tools", self.tool_settings.allow_tools.as_ref()),
            ("ask_tools", self.tool_settings.ask_tools.as_ref()),
            ("deny_tools", self.tool_settings.deny_tools.as_ref()),
        ] {
            Self::warn_unknown_patterns(
                list_name,
                list,
                &known_tool_names,
                &self.petal_event_delimiter,
            );
        }

        self.tools = match (
            &self.tool_settings.tool_allowlist,
            &self.tool_settings.tool_blocklist,
        ) {
            (Some(allow), _) => all_tools
                .into_iter()
                .filter(|(name, _)| {
                    name.as_deref()
                        .is_some_and(|n| is_tool_in_list(n, allow, &self.petal_event_delimiter))
                })
                .map(|(_, raw)| raw)
                .collect(),

            (None, Some(block)) => all_tools
                .into_iter()
                .filter(|(name, _)| {
                    !name
                        .as_deref()
                        .is_some_and(|n| is_tool_in_list(n, block, &self.petal_event_delimiter))
                })
                .map(|(_, raw)| raw)
                .collect(),

            (None, None) => all_tools.into_iter().map(|(_, raw)| raw).collect(),
        };

        Ok(())
    }

    pub fn get_history(&self) -> &[ChatMessage] {
        &self.history
    }

    fn tool_name(tool: &serde_json::Value) -> Option<String> {
        tool.get("function")?
            .get("name")?
            .as_str()
            .map(String::from)
    }

    pub fn extend_history(&mut self, messages: impl IntoIterator<Item = ChatMessage>) {
        self.history.extend(messages);
    }

    pub fn clear_history(&mut self) {
        self.history.clear()
    }

    pub fn render_history(&self, add_generation_prompt: bool) -> Result<String, InferenceError> {
        let template = self
            .template_environment
            .get_template("chat")
            .map_err(|e| InferenceError::template_render("chat", e.to_string()))?;
        let mut out = String::new();
        let len = self.history.len();

        for (i, m) in self.history.iter().enumerate() {
            let is_last = i + 1 == len;
            let rendered = template
                .render(context!(
                    role => &m.role,
                    message => &m.message,
                    tools => &self.tools,
                    add_generation_prompt => add_generation_prompt && is_last,
                ))
                .map_err(|e| InferenceError::template_render("chat", e.to_string()))?;

            out.push_str(&rendered);
        }

        Ok(out)
    }

    pub fn add_chat_message(
        &mut self,
        role: String,
        message: String,
    ) -> Result<String, InferenceError> {
        let template = self
            .template_environment
            .get_template("chat")
            .map_err(|e| InferenceError::template_render("chat", e.to_string()))?;
        let mut out = String::new();

        if self.history.is_empty() && role != "system" {
            self.history.push(ChatMessage {
                role: "system".into(),
                message: self.system_prompt.clone(),
            });

            out.push_str(
                &template
                    .render(context!(
                        role => "system",
                        message => &self.system_prompt,
                        tools => &self.tools,
                        add_generation_prompt => false,
                    ))
                    .map_err(|e| InferenceError::template_render("chat", e.to_string()))?,
            );
        }

        self.history.push(ChatMessage {
            role: role.clone(),
            message: message.clone(),
        });

        out.push_str(
            &template
                .render(context!(
                    role => &role,
                    message => &message,
                    tools => &self.tools,
                    add_generation_prompt => true,
                ))
                .map_err(|e| InferenceError::template_render("chat", e.to_string()))?,
        );

        Ok(out)
    }

    fn format_regular_payload(payload: Types) -> String {
        match payload {
            Types::Error(err) => format!("Tool error: {err}"),
            Types::Value(serde_json::Value::String(s)) => s,
            Types::Value(val) => val.to_string(),
            _ => "Tool executed successfully.".to_string(),
        }
    }

    pub fn call_tool(&mut self, response: &str) -> Result<Option<(usize, String)>, InferenceError> {
        let Some((tool_call_end, function_name, parameters)) = self.parse_tool_call(response)?
        else {
            return Ok(None);
        };

        let (petal_name, event_name) = function_name
            .split_once(&self.petal_event_delimiter)
            .ok_or_else(|| InferenceError::invalid_tool_name(&function_name))?;
        let decision = self
            .tool_settings
            .evaluate_tool(&function_name, &self.petal_event_delimiter);

        match decision {
            ToolDecision::Deny(name) => {
                return Ok(Some((
                    tool_call_end,
                    format!("Tool error: trying to call tool '{name}' from deny list."),
                )));
            }
            ToolDecision::Ask(name) => {
                let approved = tokio::task::block_in_place(|| {
                    Handle::current().block_on(request_approval(format!(
                        "Approve calling tool '{name}' with arguments: {}",
                        serde_json::Value::Object(parameters.clone())
                    )))
                })
                .map_err(|e| InferenceError::approval_request(e.to_string()))?;

                if !approved {
                    return Ok(Some((
                        tool_call_end,
                        format!("Tool execution for '{name}' was not approved."),
                    )));
                }
            }
            ToolDecision::Allow(_) => {}
        }

        let rendered = tokio::task::block_in_place(|| {
            Handle::current().block_on(async {
                let event_id = self
                    .client
                    .send_event(
                        petal_name,
                        event_name,
                        Types::Value(serde_json::Value::Object(parameters)),
                    )
                    .await
                    .map_err(|e| {
                        InferenceError::client_dispatch(
                            format!("sending event '{petal_name}::{event_name}'"),
                            e.to_string(),
                        )
                    })?;

                loop {
                    match self.client.receive_event(event_id).await.map_err(|e| {
                        InferenceError::client_dispatch(
                            format!("receiving event response for '{petal_name}::{event_name}'"),
                            e.to_string(),
                        )
                    })? {
                        ReceivedEvent::Regular(payload) => {
                            return Ok::<String, InferenceError>(Self::format_regular_payload(
                                payload,
                            ));
                        }
                        ReceivedEvent::Approval { id, message } => {
                            let approved = request_approval(message)
                                .await
                                .map_err(|e| InferenceError::approval_request(e.to_string()))?;

                            self.client
                                .respond_approval(id, approved)
                                .await
                                .map_err(|e| {
                                    InferenceError::client_dispatch(
                                        format!("sending approval response for request {id}"),
                                        e.to_string(),
                                    )
                                })?;
                        }
                        ReceivedEvent::Stream(stream_id) => {
                            let stream_items: Vec<Types> = self
                                .client
                                .collect_stream_vec(stream_id)
                                .await
                                .map_err(|e| {
                                    InferenceError::client_dispatch(
                                        format!(
                                            "collecting stream for '{petal_name}::{event_name}'"
                                        ),
                                        e.to_string(),
                                    )
                                })?;

                            let json_items: Vec<serde_json::Value> = stream_items
                                .into_iter()
                                .map(|item| match item {
                                    Types::Value(v) => v,
                                    Types::Error(e) => serde_json::json!({ "error": e }),
                                    other => serde_json::json!(format!("{other:?}")),
                                })
                                .collect();

                            return Ok::<String, InferenceError>(
                                serde_json::Value::Array(json_items).to_string(),
                            );
                        }
                    }
                }
            })
        })?;

        Ok(Some((tool_call_end, rendered)))
    }

    fn parse_tool_call(
        &self,
        text: &str,
    ) -> Result<Option<(usize, String, Map<String, serde_json::Value>)>, InferenceError> {
        let Some(re) = &self.function_regex else {
            return Self::try_parse_json_envelope(text);
        };

        let Some(caps) = re.captures(text) else {
            return Ok(None);
        };

        let tool_call_end = caps
            .get(0)
            .ok_or_else(|| {
                InferenceError::tool_parse(text, "function_regex produced no full match")
            })?
            .end();

        if caps.len() >= 3 {
            let name = caps
                .get(1)
                .ok_or_else(|| {
                    InferenceError::tool_parse(
                        text,
                        "function_regex missing capture group 1 (name)",
                    )
                })?
                .as_str()
                .to_string();
            let body = caps.get(2).map(|m| m.as_str()).unwrap_or("");

            let params = match &self.parameter_regex {
                Some(pre) => Self::parse_xml_params(pre, body),
                None => Self::parse_json_args(body)?,
            };
            Ok(Some((tool_call_end, name, params)))
        } else {
            let body = caps
                .get(1)
                .map(|m| m.as_str())
                .or_else(|| caps.get(0).map(|m| m.as_str()))
                .ok_or_else(|| {
                    InferenceError::tool_parse(text, "function_regex produced empty match")
                })?;
            let (name, params) = Self::parse_json_envelope(body)?;
            Ok(Some((tool_call_end, name, params)))
        }
    }

    fn parse_xml_params(re: &Regex, body: &str) -> Map<String, serde_json::Value> {
        let mut parameters = Map::new();
        for caps in re.captures_iter(body) {
            let Some(name) = caps.get(1).map(|m| m.as_str()) else {
                continue;
            };
            let Some(raw) = caps.get(2).map(|m| m.as_str().trim()) else {
                continue;
            };
            let value = serde_json::from_str(raw)
                .unwrap_or_else(|_| serde_json::Value::String(raw.to_string()));
            parameters.insert(name.to_string(), value);
        }
        parameters
    }

    fn parse_json_args(body: &str) -> Result<Map<String, serde_json::Value>, InferenceError> {
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Ok(Map::new());
        }
        let parsed: serde_json::Value = serde_json::from_str(trimmed)
            .map_err(|e| InferenceError::invalid_json("tool arguments", trimmed, e))?;
        match parsed {
            serde_json::Value::Object(m) => Ok(m),
            serde_json::Value::Null => Ok(Map::new()),
            other => Err(InferenceError::invalid_arguments_type(
                "JSON object",
                other.to_string(),
            )),
        }
    }

    fn parse_json_envelope(
        body: &str,
    ) -> Result<(String, Map<String, serde_json::Value>), InferenceError> {
        let trimmed = body.trim();
        let parsed: serde_json::Value = serde_json::from_str(trimmed)
            .map_err(|e| InferenceError::invalid_json("tool call envelope", trimmed, e))?;

        let mut map = match parsed {
            serde_json::Value::Object(m) => m,
            other => {
                return Err(InferenceError::tool_parse(
                    trimmed,
                    format!("JSON tool call envelope must be an object, got {other}"),
                ));
            }
        };

        let name = map
            .remove("name")
            .and_then(|v| v.as_str().map(String::from))
            .ok_or(InferenceError::MissingToolField { field: "name" })?;

        let args = map
            .remove("arguments")
            .or_else(|| map.remove("parameters"))
            .unwrap_or(serde_json::Value::Object(Map::new()));

        let params = match args {
            serde_json::Value::Object(m) => m,
            serde_json::Value::String(s) => match serde_json::from_str::<serde_json::Value>(&s) {
                Ok(serde_json::Value::Object(m)) => m,
                Ok(other) => {
                    return Err(InferenceError::tool_parse(
                        &s,
                        format!(
                            "serialized 'arguments' string must decode to a JSON object, got {other}"
                        ),
                    ));
                }
                Err(e) => {
                    return Err(InferenceError::invalid_json(
                        "serialized 'arguments' string",
                        &s,
                        e,
                    ));
                }
            },
            serde_json::Value::Null => Map::new(),
            other => {
                return Err(InferenceError::tool_parse(
                    other.to_string(),
                    "'arguments' or 'parameters' must be a JSON object or JSON-encoded object string",
                ));
            }
        };

        Ok((name, params))
    }

    fn try_parse_json_envelope(
        text: &str,
    ) -> Result<Option<(usize, String, Map<String, serde_json::Value>)>, InferenceError> {
        let trimmed = text.trim();
        let Ok(parsed) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            return Ok(None);
        };
        let serde_json::Value::Object(map) = &parsed else {
            return Ok(None);
        };
        if !map.contains_key("name") {
            return Ok(None);
        }
        let tool_call_end = text.trim_end().len();
        let (name, params) = Self::parse_json_envelope(trimmed)?;
        Ok(Some((tool_call_end, name, params)))
    }
}
