use crate::{OpenAiContextManager, resolve_openai_api_key};
use chryzantema_error::InferenceError;
use chryzantema_proto::{ApiType, OpenAiModelParameters};
use reqwest::Client as HttpClient;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::RwLock;

pub const MAX_TOOL_STEPS: usize = 8;

#[derive(Clone)]
pub struct OpenAiContextSession {
    pub context_manager: Arc<RwLock<OpenAiContextManager>>,
    pub http_client: HttpClient,
    pub chat_mode: Arc<AtomicBool>,
    pub api_type: ApiType,
}

impl OpenAiContextSession {
    pub fn new(
        context_manager: OpenAiContextManager,
        http_client: HttpClient,
        chat_mode: bool,
        api_type: ApiType,
    ) -> Self {
        Self {
            context_manager: Arc::new(RwLock::new(context_manager)),
            http_client,
            chat_mode: Arc::new(AtomicBool::new(chat_mode)),
            api_type,
        }
    }

    pub fn is_chat_mode(&self) -> bool {
        self.chat_mode.load(Ordering::Acquire)
    }

    pub fn set_chat_mode(&self, enabled: bool) {
        self.chat_mode.store(enabled, Ordering::Release);
    }

    pub async fn ask(
        &self,
        model_params: &OpenAiModelParameters,
        role: String,
        message: String,
        reasoning_effort: String,
    ) -> Result<String, InferenceError> {
        let api_key = resolve_openai_api_key()?;
        let chat_mode = self.is_chat_mode();

        {
            let mut mgr = self.context_manager.write().await;
            if !chat_mode {
                mgr.clear_history();
            }
            mgr.push_message(role, message);
        }

        let base_url = model_params.base_url.trim_end_matches('/');
        let effort = reasoning_effort.trim().to_ascii_lowercase();
        let use_reasoning_effort = !effort.is_empty() && effort != "none";

        let mut response_input: Vec<Value> = Vec::new();
        if matches!(self.api_type, ApiType::Response) {
            let mgr = self.context_manager.read().await;
            response_input = mgr.to_openai_messages();
        }

        let mut reply_text = String::new();

        for _step in 0..MAX_TOOL_STEPS {
            let (url, payload) = match self.api_type {
                ApiType::ChatCompletion => {
                    let (messages, tools) = {
                        let mgr = self.context_manager.read().await;
                        (mgr.to_openai_messages(), mgr.tools.clone())
                    };
                    let url = format!("{base_url}/chat/completions");
                    let mut payload = json!({
                        "model": model_params.model,
                        "messages": messages,
                    });
                    if !tools.is_empty() {
                        payload["tools"] = Value::Array(tools);
                    }
                    if use_reasoning_effort {
                        payload["reasoning_effort"] = json!(effort);
                    } else if let Some(temp) = model_params.temperature {
                        payload["temperature"] = json!(temp);
                    }
                    if let Some(max_tokens) = model_params.max_tokens {
                        if use_reasoning_effort {
                            payload["max_completion_tokens"] = json!(max_tokens);
                        } else {
                            payload["max_tokens"] = json!(max_tokens);
                        }
                    }
                    (url, payload)
                }
                ApiType::Response => {
                    let tools = {
                        let mgr = self.context_manager.read().await;
                        mgr.tools.clone()
                    };
                    let url = format!("{base_url}/responses");
                    let mut payload = json!({
                        "model": model_params.model,
                        "input": response_input,
                    });
                    if !tools.is_empty() {
                        payload["tools"] = Value::Array(to_responses_tools(&tools));
                    }
                    if use_reasoning_effort {
                        payload["reasoning"] = json!({ "effort": effort });
                    } else if let Some(temp) = model_params.temperature {
                        payload["temperature"] = json!(temp);
                    }
                    if let Some(max_tokens) = model_params.max_tokens {
                        payload["max_output_tokens"] = json!(max_tokens);
                    }
                    (url, payload)
                }
            };

            let resp = self
                .http_client
                .post(&url)
                .bearer_auth(&api_key)
                .timeout(Duration::from_secs(model_params.timeout_secs))
                .json(&payload)
                .send()
                .await
                .map_err(|e| InferenceError::custom(format!("OpenAI HTTP request failed: {e}")))?;

            let status = resp.status();
            let raw_body = resp.text().await.map_err(|e| {
                InferenceError::custom(format!("Failed reading OpenAI response body: {e}"))
            })?;

            if !status.is_success() {
                return Err(InferenceError::custom(format!(
                    "OpenAI API returned {status}: {raw_body}"
                )));
            }

            let parsed: Value = serde_json::from_str(&raw_body)
                .map_err(|e| InferenceError::invalid_json("OpenAI response", &raw_body, e))?;

            match self.api_type {
                ApiType::ChatCompletion => {
                    let assistant_msg = parsed
                        .get("choices")
                        .and_then(|c| c.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|first| first.get("message"))
                        .ok_or_else(|| {
                            InferenceError::custom("OpenAI response missing choices[0].message")
                        })?;

                    if let Some(tool_calls) =
                        assistant_msg.get("tool_calls").and_then(|t| t.as_array())
                    {
                        if !tool_calls.is_empty() {
                            let content = assistant_msg
                                .get("content")
                                .and_then(|c| c.as_str())
                                .unwrap_or("")
                                .to_string();

                            if !content.is_empty() {
                                let mut mgr = self.context_manager.write().await;
                                mgr.push_message("assistant", content);
                            }

                            for call in tool_calls {
                                let fn_name = call
                                    .get("function")
                                    .and_then(|f| f.get("name"))
                                    .and_then(|n| n.as_str())
                                    .ok_or(InferenceError::MissingToolField { field: "name" })?;

                                let fn_args = call
                                    .get("function")
                                    .and_then(|f| f.get("arguments"))
                                    .and_then(|a| a.as_str())
                                    .unwrap_or("{}");

                                let mgr_arc = Arc::clone(&self.context_manager);
                                let tool_result = {
                                    let guard = mgr_arc.read().await;
                                    guard.call_tool(fn_name, fn_args).await?
                                };

                                let mut mgr = self.context_manager.write().await;
                                mgr.push_message("tool", tool_result);
                            }
                            continue;
                        }
                    }

                    reply_text = assistant_msg
                        .get("content")
                        .and_then(|c| c.as_str())
                        .unwrap_or("")
                        .to_string();
                }
                ApiType::Response => {
                    let output =
                        parsed
                            .get("output")
                            .and_then(|o| o.as_array())
                            .ok_or_else(|| {
                                InferenceError::custom("OpenAI response missing output array")
                            })?;

                    let mut tool_calls = Vec::new();
                    let mut text_parts = Vec::new();

                    for item in output {
                        match item.get("type").and_then(|t| t.as_str()) {
                            Some("function_call") => tool_calls.push(item),
                            Some("message") => {
                                if let Some(content) =
                                    item.get("content").and_then(|c| c.as_array())
                                {
                                    for part in content {
                                        if let Some(txt) = part
                                            .get("text")
                                            .and_then(|t| t.as_str())
                                            .filter(|s| !s.is_empty())
                                        {
                                            text_parts.push(txt.to_string());
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }

                    if !tool_calls.is_empty() {
                        for call in tool_calls {
                            let call_id = call
                                .get("call_id")
                                .or_else(|| call.get("id"))
                                .and_then(|v| v.as_str())
                                .ok_or(InferenceError::MissingToolField { field: "call_id" })?;

                            let fn_name = call
                                .get("name")
                                .and_then(|n| n.as_str())
                                .ok_or(InferenceError::MissingToolField { field: "name" })?;

                            let fn_args = call
                                .get("arguments")
                                .and_then(|a| a.as_str())
                                .unwrap_or("{}");

                            // Echo the function_call item into `input` so the next turn has context.
                            response_input.push(json!({
                                "type": "function_call",
                                "call_id": call_id,
                                "name": fn_name,
                                "arguments": fn_args,
                            }));

                            let mgr_arc = Arc::clone(&self.context_manager);
                            let tool_result = {
                                let guard = mgr_arc.read().await;
                                guard.call_tool(fn_name, fn_args).await?
                            };

                            response_input.push(json!({
                                "type": "function_call_output",
                                "call_id": call_id,
                                "output": tool_result,
                            }));
                        }
                        continue;
                    }

                    reply_text = if !text_parts.is_empty() {
                        text_parts.join("\n")
                    } else {
                        parsed
                            .get("output_text")
                            .and_then(|t| t.as_str())
                            .unwrap_or("")
                            .to_string()
                    };
                }
            }

            {
                let mut mgr = self.context_manager.write().await;
                if chat_mode {
                    mgr.push_message("assistant", reply_text.clone());
                } else {
                    mgr.clear_history();
                }
            }
            break;
        }

        Ok(reply_text)
    }
}

fn to_responses_tools(tools: &[Value]) -> Vec<Value> {
    tools
        .iter()
        .map(|tool| {
            if tool.get("type").and_then(|t| t.as_str()) == Some("function")
                && tool.get("function").is_some()
            {
                let func = &tool["function"];
                let mut out = json!({
                    "type": "function",
                    "name": func.get("name").cloned().unwrap_or(Value::Null),
                });
                if let Some(desc) = func.get("description") {
                    out["description"] = desc.clone();
                }
                if let Some(params) = func.get("parameters") {
                    out["parameters"] = params.clone();
                }
                out
            } else {
                tool.clone()
            }
        })
        .collect()
}
