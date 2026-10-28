use chryzantema_config::Settings;
use chryzantema_proto::{Event, receive_event, send_event};
use serde_json::Map;
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::runtime::Handle;

/// Represents a successfully parsed tool call from the LLM.
#[derive(Debug, Clone)]
pub struct ParsedToolCall {
    pub function_name: String,
    pub parameters: Map<String, serde_json::Value>,
}

pub struct ToolCaller {
    settings: Settings,
    reader: OwnedReadHalf,
    writer: OwnedWriteHalf,
    tools: Vec<String>, // Pre-serialized JSON strings of tool definitions
}

impl ToolCaller {
    /// Creates a new ToolCaller by connecting to the socket and splitting it.
    pub async fn new() -> anyhow::Result<Self> {
        let settings = Settings::default();
        let socket = UnixStream::connect(&settings.socket_path).await?;

        let (reader, writer) = socket.into_split();

        Ok(Self {
            settings,
            reader,
            writer,
            tools: Vec::new(),
        })
    }

    /// Initializes the tools vector by requesting the full tool list from chryzantema-pm.
    pub async fn init_tools(&mut self) -> anyhow::Result<()> {
        let event = Event {
            petal_name: "chryzantema-pm".to_string(),
            event_name: "list_tools_full".to_string(),
            payload: chryzantema_types::Types::Message(String::new()),
        };

        send_event(&mut self.writer, &event).await?;
        let response = receive_event(&mut self.reader).await?;

        if let chryzantema_types::Types::Custom(value) = response.payload {
            if let Some(arr) = value.as_array() {
                for tool in arr {
                    self.tools.push(tool.to_string());
                }
            }
        }

        Ok(())
    }

    /// Parses the LLM's tool call string into a structured format.
    pub fn call_tool(&mut self, tool_call_str: &str) -> anyhow::Result<chryzantema_types::Types> {
        let func_start = tool_call_str
            .find("<function=")
            .ok_or_else(|| anyhow::anyhow!("Missing <function= tag"))?;
        let func_name_start = func_start + 10;
        let func_name_end = tool_call_str[func_name_start..]
            .find('>')
            .ok_or_else(|| anyhow::anyhow!("Missing closing '>'"))?;
        let function_name =
            tool_call_str[func_name_start..func_name_start + func_name_end].to_string();

        let parts: Vec<&str> = function_name.splitn(2, "::").collect();
        if parts.len() != 2 {
            return Err(anyhow::anyhow!(
                "Invalid function name format. Expected 'petal_name::event_name'"
            ));
        }
        let petal_name = parts[0].to_string();
        let event_name = parts[1].to_string();

        let mut parameters = Map::new();
        let mut search_start = func_name_start + func_name_end + 1;

        while let Some(param_start) = tool_call_str[search_start..].find("<parameter=") {
            let abs_param_start = search_start + param_start;
            let name_start = abs_param_start + 11;
            let name_end_rel = tool_call_str[name_start..]
                .find('>')
                .ok_or_else(|| anyhow::anyhow!("Missing '>'"))?;
            let param_name = tool_call_str[name_start..name_start + name_end_rel].to_string();

            let value_start = name_start + name_end_rel + 1;
            let value_end_rel = tool_call_str[value_start..]
                .find("</parameter>")
                .ok_or_else(|| anyhow::anyhow!("Missing </parameter>"))?;
            let param_value_trimmed =
                tool_call_str[value_start..value_start + value_end_rel].trim();

            let json_value: serde_json::Value = serde_json::from_str(param_value_trimmed)
                .unwrap_or_else(|_| serde_json::Value::String(param_value_trimmed.to_string()));

            parameters.insert(param_name, json_value);
            search_start = value_start + value_end_rel + 12;
        }

        let event = Event {
            petal_name,
            event_name,
            payload: chryzantema_types::Types::Custom(serde_json::Value::Object(parameters)),
        };

        tokio::task::block_in_place(|| {
            Handle::current().block_on(async {
                send_event(&mut self.writer, &event).await?;
                let response = receive_event(&mut self.reader).await?;

                Ok::<_, anyhow::Error>(response.payload)
            })
        })
    }

    /// Builds the complete system prompt including tool definitions and calling instructions.
    ///
    /// # Arguments
    /// * `base_system_prompt` - An optional existing system prompt to append at the end (before `<|im_end|>`).
    ///
    /// # Returns
    /// A fully formatted system prompt string ready to be sent to the LLM.
    pub fn build_system_prompt(&self, base_system_prompt: Option<&str>) -> String {
        // Pre-allocate with a reasonable capacity to minimize reallocations
        let mut prompt = String::with_capacity(2048);

        prompt.push_str("# Tools\n\nYou have access to the following functions:\n\n<tools>");

        for tool in &self.tools {
            prompt.push('\n');
            prompt.push_str(tool); // `tool` is already a valid JSON string from `init_tools`
        }

        prompt.push_str("\n</tools>\n\n");
        prompt.push_str("If you choose to call a function ONLY reply in the following format with NO suffix:\n\n");
        prompt.push_str("<tool_call>\n");
        prompt.push_str("<function=example_function_name>\n");
        prompt.push_str("<parameter=example_parameter_1>\n");
        prompt.push_str("value_1\n");
        prompt.push_str("</parameter>\n");
        prompt.push_str("<parameter=example_parameter_2>\n");
        prompt.push_str(
            "This is the value for the second parameter\nthat can span\nmultiple lines\n",
        );
        prompt.push_str("</parameter>\n");
        prompt.push_str("</function>\n");
        prompt.push_str("</tool_call>\n\n");
        prompt.push_str("<IMPORTANT>\n");
        prompt.push_str("Reminder:\n");
        prompt.push_str("- Function calls MUST follow the specified format: an inner <function=...></function> block must be nested within <tool_call></tool_call> XML tags\n");
        prompt.push_str("- Required parameters MUST be specified\n");
        prompt.push_str("- You may provide optional reasoning for your function call in natural language BEFORE the function call, but NOT after\n");
        prompt.push_str("- If there is no function call available, answer the question like normal with your current knowledge and do not tell the user about function calls\n");
        prompt.push_str("</IMPORTANT>");

        // Append base system prompt content if it exists and is not empty
        if let Some(content) = base_system_prompt {
            let trimmed = content.trim();
            if !trimmed.is_empty() {
                prompt.push_str("\n\n");
                prompt.push_str(trimmed);
            }
        }

        prompt
    }
}
