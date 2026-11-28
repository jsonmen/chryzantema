use minijinja::{Environment, context};
use regex::Regex;
use serde_json::Map;

use chryzantema_config::PUBLIC_SERVER_CONFIG;
use chryzantema_error::InferenceError;
use chryzantema_proto::{ChatMessage, Event, receive_event, send_event};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::runtime::Handle;

pub struct ContextManager<'a> {
    template_environment: Environment<'a>,
    system_prompt: String,
    history: Vec<ChatMessage>,
    reader: OwnedReadHalf,
    writer: OwnedWriteHalf,
    tools: Vec<String>,
    function_regex: Option<Regex>,
    parameter_regex: Option<Regex>,
    tool_allowlist: Option<Vec<String>>,
    tool_blocklist: Option<Vec<String>>,
}

impl<'a> ContextManager<'a> {
    pub async fn new(
        system_prompt: String,
        chat_template: String,
        function_regex: Option<String>,
        parameter_regex: Option<String>,
        tool_allowlist: Option<Vec<String>>,
        tool_blocklist: Option<Vec<String>>,
    ) -> Result<Self, InferenceError> {
        let settings = PUBLIC_SERVER_CONFIG.get().ok_or_else(|| {
            InferenceError::config("Can't get server config in llama-cpp", None::<String>)
        })?;

        let socket = UnixStream::connect(&settings.socket_path).await?;
        let (reader, writer) = socket.into_split();

        let mut template_environment = Environment::new();
        template_environment.add_template_owned(String::from("chat"), chat_template)?;

        Ok(Self {
            template_environment,
            system_prompt,
            history: Vec::new(),
            reader,
            writer,
            tools: Vec::new(),
            function_regex: function_regex.as_deref().map(Regex::new).transpose()?,
            parameter_regex: parameter_regex.as_deref().map(Regex::new).transpose()?,
            tool_allowlist,
            tool_blocklist,
        })
    }

    pub async fn init_tools(&mut self) -> Result<(), InferenceError> {
        let event = Event {
            id: 0,
            petal_name: "chryzantema-pm".to_string(),
            event_name: "list_tools_full".to_string(),
            // The `list_tools_full` handler does not read the payload,
            // so `Trigger` is the semantically correct "no data" choice.
            payload: chryzantema_types::Types::Trigger,
        };

        send_event(&mut self.writer, &event).await?;
        let response = receive_event(&mut self.reader).await?;

        // Pair every advertised tool with its qualified `petal_name::event_name`
        // so the filters below have something to match against. Tools without a
        // usable name count as non-matching (they only survive when no filter
        // is configured at all).
        let all_tools: Vec<(Option<String>, String)> = match response.payload {
            chryzantema_types::Types::Value(value) => match value.as_array() {
                Some(arr) => arr
                    .iter()
                    .map(|tool| {
                        let name = Self::tool_name(tool);

                        (name, tool.to_string())
                    })
                    .collect(),
                None => Vec::new(),
            },
            _ => Vec::new(),
        };

        // Precedence: allowlist > blocklist > no filtering. Patterns that
        // match nothing are silently skipped.
        self.tools = match (&self.tool_allowlist, &self.tool_blocklist) {
            // Allowlist configured: keep only matching tools; the blocklist
            // is not consulted at all.
            (Some(allow), _) => all_tools
                .into_iter()
                .filter(|(name, _)| {
                    name.as_deref()
                        .is_some_and(|n| allow.iter().any(|p| Self::tool_matches(n, p)))
                })
                .map(|(_, raw)| raw)
                .collect(),

            // No allowlist: drop every tool the blocklist matches.
            (None, Some(block)) => all_tools
                .into_iter()
                .filter(|(name, _)| {
                    !name
                        .as_deref()
                        .is_some_and(|n| block.iter().any(|p| Self::tool_matches(n, p)))
                })
                .map(|(_, raw)| raw)
                .collect(),

            // Neither configured: pass everything through untouched.
            (None, None) => all_tools.into_iter().map(|(_, raw)| raw).collect(),
        };
        Ok(())
    }

    pub fn get_history(&self) -> &[ChatMessage] {
        &self.history
    }
    /// Extracts the qualified tool name (`petal_name::event_name`) from a
    /// serialized ToolDefinition. Adjust the field name here if your
    /// ToolDefinition ever serializes it differently.
    fn tool_name(tool: &serde_json::Value) -> Option<String> {
        tool.get("function")?
            .get("name")?
            .as_str()
            .map(String::from)
    }

    /// Pattern semantics (tool names are always `petal_name::event_name`):
    /// - `petal::event` -> matches exactly that one tool
    /// - `petal` -> matches every tool of that petal (prefix `petal::`)
    /// - a bare event name can never match anything: without `::` a pattern
    ///   is always read as a petal name, never as an event name
    fn tool_matches(tool_name: &str, pattern: &str) -> bool {
        if tool_name == pattern {
            return true;
        }

        !pattern.contains("::")
            && tool_name
                .strip_prefix(pattern)
                .is_some_and(|rest| rest.starts_with("::"))
    }
    /// Bulk-appends messages to the history without rendering.
    pub fn extend_history(&mut self, messages: impl IntoIterator<Item = ChatMessage>) {
        self.history.extend(messages);
    }
    pub fn clear_history(&mut self) {
        self.history.clear()
    }

    /// Renders the entire history by applying the per-message template to each
    /// message in order. The `add_generation_prompt` flag is passed only on the
    /// last message, so the template emits `<|im_start|>assistant\n` right after
    /// the final turn.
    pub fn render_history(&self, add_generation_prompt: bool) -> Result<String, InferenceError> {
        let template = self.template_environment.get_template("chat")?;
        let mut out = String::new();
        let len = self.history.len();

        for (i, m) in self.history.iter().enumerate() {
            let is_last = i + 1 == len;
            let rendered = template.render(context!(
            role => &m.role,
            message => &m.message,
            add_generation_prompt => add_generation_prompt && is_last,
            ))?;

            out.push_str(&rendered);
        }

        Ok(out)
    }

    pub fn add_chat_message(
        &mut self,
        role: String,
        message: String,
    ) -> Result<String, InferenceError> {
        let template = self.template_environment.get_template("chat")?;
        let mut out = String::new();

        if self.history.is_empty() && role != "system" {
            // only system prompt and tool definition without special tokens
            let sys_content = template.render(context!(
            raw => true,
            role => "system",
            message => &self.system_prompt,
            tools => &self.tools,
            ))?;
            self.history.push(ChatMessage {
                role: "system".into(),
                message: sys_content,
            });

            out.push_str(&template.render(context!(
            role => "system",
            message => &self.system_prompt,
            tools => &self.tools,
            add_generation_prompt => false,
            ))?);
        }

        self.history.push(ChatMessage {
            role: role.clone(),
            message: message.clone(),
        });

        out.push_str(&template.render(context!(
        role => &role,
        message => &message,
        add_generation_prompt => true,
        ))?);

        Ok(out)
    }

    /// Parses the LLM's tool call string, dispatches the event, and returns
    /// the tool result as a plain `String` ready to be fed back to the model.
    pub fn call_tool(&mut self, response: &str) -> Result<Option<(usize, String)>, InferenceError> {
        let Some((tool_call_end, function_name, parameters)) = self.parse_tool_call(response)?
        else {
            return Ok(None);
        };

        let (petal_name, event_name) = function_name.split_once("::").ok_or_else(|| {
            InferenceError::tool_parse(
                &function_name,
                "Invalid function name. Expected 'petal_name::event_name'",
            )
        })?;

        let event = Event {
            id: 0,
            petal_name: petal_name.to_string(),
            event_name: event_name.to_string(),
            payload: chryzantema_types::Types::Value(serde_json::Value::Object(parameters)),
        };

        let rendered = tokio::task::block_in_place(|| {
            Handle::current().block_on(async {
                send_event(&mut self.writer, &event).await?;
                let response = receive_event(&mut self.reader).await?;
                Ok::<String, InferenceError>(match response.payload {
                    chryzantema_types::Types::Error(err) => format!("Error: {}", err),
                    // Preserve prior `Types::Message(msg) => msg` behaviour for
                    // tools that now return their text as `Value(String)`.
                    chryzantema_types::Types::Value(serde_json::Value::String(s)) => s,
                    chryzantema_types::Types::Value(val) => val.to_string(),
                    _ => "Tool executed successfully.".to_string(),
                })
            })
        })?;

        Ok(Some((tool_call_end, rendered)))
    }

    // ------------------------------------------------------------------
    // Parsing helpers
    // ------------------------------------------------------------------

    /// Returns `(function_name, parameters)`.
    ///
    /// Strategy:
    /// - If `function_regex` is present:
    /// - 2+ capture groups → group 1 = name, group 2 = body.
    /// - 1 capture group → group 1 = full JSON envelope (name inside).
    /// - If `function_regex` is absent → the whole text is treated as JSON.
    ///
    /// Parameter extraction from the body:
    /// - `parameter_regex = Some` → XML-style `<parameter=k>v</parameter>`.
    /// - `parameter_regex = None` → body is JSON (envelope or bare args).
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

        // Byte offset just past the end of the whole regex match (group 0).
        // `Match::end()` is exclusive, so this is the position right after the
        // closing token of the tool call (e.g. after `</tool_call>` or
        // `</function>` depending on the regex).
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
                    InferenceError::tool_parse(text, "function_regex missing name group")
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

    /// Parses `<parameter=k>v</parameter>` entries from `body`.
    /// Each value is tried as JSON; on failure it's stored as a string.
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

    /// Parses a JSON body that contains only the arguments object.
    fn parse_json_args(body: &str) -> Result<Map<String, serde_json::Value>, InferenceError> {
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Ok(Map::new());
        }
        let parsed: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|e| InferenceError::invalid_json(trimmed, e))?;
        match parsed {
            serde_json::Value::Object(m) => Ok(m),
            serde_json::Value::Null => Ok(Map::new()),
            other => Err(InferenceError::invalid_arguments_type(
                "JSON object",
                other.to_string(),
            )),
        }
    }

    /// Parses the `{"name": ..., "arguments": {...}}` envelope
    /// (and tolerates `"parameters"` or a JSON-string `arguments` field).
    /// Also handles a bare args object if no `name` is present — but a name
    /// is required, so that case is an error.
    fn parse_json_envelope(
        body: &str,
    ) -> Result<(String, Map<String, serde_json::Value>), InferenceError> {
        let trimmed = body.trim();
        let parsed: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|e| InferenceError::invalid_json(trimmed, e))?;

        let mut map = match parsed {
            serde_json::Value::Object(m) => m,
            other => {
                return Err(InferenceError::tool_parse(
                    trimmed,
                    format!("tool call body must be a JSON object, got {}", other),
                ));
            }
        };

        let name = map
            .remove("name")
            .and_then(|v| v.as_str().map(String::from))
            .ok_or_else(|| InferenceError::MissingToolField { field: "name" })?;

        let args = map
            .remove("arguments")
            .or_else(|| map.remove("parameters"))
            .unwrap_or(serde_json::Value::Object(Map::new()));

        let params = match args {
            serde_json::Value::Object(m) => m,
            serde_json::Value::String(s) => {
                // Some models emit arguments as a JSON-encoded string
                match serde_json::from_str::<serde_json::Value>(&s) {
                    Ok(serde_json::Value::Object(m)) => m,
                    _ => {
                        return Err(InferenceError::tool_parse(
                            &s,
                            "'arguments' string is not a JSON object",
                        ));
                    }
                }
            }
            serde_json::Value::Null => Map::new(),
            other => {
                return Err(InferenceError::tool_parse(
                    other.to_string(),
                    "'arguments' field must be an object",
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
        // End of the JSON content in the original string (after trimming trailing
        // whitespace only, so leading whitespace is preserved in the offset).
        let tool_call_end = text.trim_end().len();
        let (name, params) = Self::parse_json_envelope(trimmed)?;
        Ok(Some((tool_call_end, name, params)))
    }
}
