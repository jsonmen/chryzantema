use crate::session::{LlamaCppContext, LlamaSamplerSend, LlamaSession};

use crate::tool_caller::ToolCaller;
use crate::types::{ModelEntry, ModelMeta};
use chryzantema_petal::Petal;
use chryzantema_types::Types;
use llama_cpp_2::model::{LlamaChatTemplate, LlamaModel};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
struct LoadedModelPayload {
    pub name: String,
    #[serde(flatten)]
    pub entry: ModelEntry,
}

#[derive(Deserialize)]
struct ChatMsgPayload {
    role: String,
    message: String,
}

#[derive(Deserialize)]
struct ChatMetaPayload {
    title: String,
    messages: Vec<ChatMsgPayload>,
}

pub fn register_events(plugin: &mut Petal<LlamaCppContext>) {
    // --- Event: ask ---
    plugin.register_event("ask", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let default_model_key = ctx.current_model_name.clone();

        Box::pin(async move {
            if let Types::ChatMessage { role, message } = payload {
                let mut sessions = active_sessions
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;
                let default_key_lock = default_model_key
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

                let target_model = default_key_lock
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("No default model loaded in session"))?;

                if let Some(session) = sessions.get_mut(target_model) {
                    let result_text = session.ask(role, message)?;
                    if let Some(tool_call) = LlamaSession::extract_tool_call(&result_text) {
                        let tool_response_types = session.with_tool_caller_mut(|tool_caller| {
                            tool_caller.call_tool(&tool_call)
                        })?;
                        let tool_response = match tool_response_types {
                            chryzantema_types::Types::Message(msg) => msg,
                            chryzantema_types::Types::ErrorMessage(err) => {
                                format!("Error: {}", err)
                            }
                            chryzantema_types::Types::Custom(val) => val.to_string(),
                            _ => "Tool executed successfully.".to_string(),
                        };
                        let final_answer =
                            session.append_tool_result_and_generate(&tool_response)?;
                        Ok(Types::Message(final_answer))
                    } else {
                        Ok(Types::Message(result_text))
                    }
                } else {
                    Ok(Types::ErrorMessage("No session loaded".to_string()))
                }
            } else {
                Ok(Types::ErrorMessage("Wrong data type for 'ask'".to_string()))
            }
        })
    });

    // --- Event: load_chat ---
    plugin.register_event("load_chat", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let default_model_key = ctx.current_model_name.clone();

        Box::pin(async move {
            if let Types::Custom(value) = payload {
                let meta_payload: ChatMetaPayload = match serde_json::from_value(value) {
                    Ok(parsed) => parsed,
                    Err(e) => {
                        return Ok(Types::ErrorMessage(format!(
                            "Failed to parse ChatMeta payload: {:?}",
                            e
                        )));
                    }
                };

                let mut sessions = active_sessions
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;
                let default_key_lock = default_model_key
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

                let target_model = default_key_lock
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("No default model loaded in session"))?;

                if let Some(session) = sessions.get_mut(target_model) {
                    let chat_tuples: Vec<(String, String)> = meta_payload
                        .messages
                        .into_iter()
                        .map(|m| (m.role, m.message))
                        .collect();

                    session.load_chat_history(chat_tuples)?;
                    Ok(Types::Message(format!(
                        "Successfully loaded chat '{}' into active session",
                        meta_payload.title
                    )))
                } else {
                    Ok(Types::ErrorMessage("No active session loaded".to_string()))
                }
            } else {
                Ok(Types::ErrorMessage(
                    "Expected Types::Custom payload for load_chat".to_string(),
                ))
            }
        })
    });

    // --- Event: load ---
    plugin.register_event("load", |payload, ctx| {
        let backend = ctx.backend.clone();
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let (model_name, model_entry) = match payload {
                Types::Custom(value) => {
                    if let Ok(wrapper) = serde_json::from_value::<LoadedModelPayload>(value.clone())
                    {
                        (wrapper.name, wrapper.entry)
                    } else if let Ok(entry) = serde_json::from_value::<ModelEntry>(value) {
                        let current_name = match &entry.meta {
                            ModelMeta::LlamaCpp { path, .. } => PathBuf::from(path)
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("llama_model")
                                .to_string(),
                            _ => "llama_model".to_string(),
                        };
                        (current_name, entry)
                    } else {
                        return Ok(Types::ErrorMessage(
                            "Failed to deserialize ModelEntry from custom payload".to_string(),
                        ));
                    }
                }
                _ => {
                    return Ok(Types::ErrorMessage(
                        "Expected Types::Custom containing ModelEntry payload".to_string(),
                    ));
                }
            };

            let (path_str, params) = match model_entry.meta {
                ModelMeta::LlamaCpp { path, params } => (path, params),
                _ => {
                    return Ok(Types::ErrorMessage(
                        "llama-cpp petal only supports ModelMeta::LlamaCpp".to_string(),
                    ));
                }
            };

            // --- 1. Initialize ToolCaller asynchronously HERE ---
            let mut tool_caller = match ToolCaller::new().await {
                Ok(tc) => tc,
                Err(e) => {
                    return Ok(Types::ErrorMessage(format!(
                        "Failed to initialize ToolCaller: {}",
                        e
                    )));
                }
            };
            match tool_caller.init_tools().await {
                Ok(_) => (),
                Err(e) => {
                    return Ok(Types::ErrorMessage(format!(
                        "Failed to initialize ToolCaller: {}",
                        e
                    )));
                }
            };
            let sp = tool_caller.build_system_prompt(Some(&model_entry.system_prompt));
            tracing::info!("system prompt: {:?}", sp);

            let mut in_session_name = model_name.clone();
            let model_params = params.get_model_params();
            let ctx_params = params.get_ctx_params();
            let sampler = LlamaSamplerSend(params.get_sampler());
            let template = LlamaChatTemplate::new(&params.chat_template)?;

            let model =
                LlamaModel::load_from_file(&backend, PathBuf::from(&path_str), &model_params)?;

            // --- 2. Call SYNCHRONOUS new_session, passing the tool_caller ---
            let session = LlamaSession::new_session(
                model_name.clone(),
                model,
                sp,
                params,
                sampler,
                template,
                backend,
                ctx_params,
                tool_caller, // <-- Passed in
            );

            // --- 3. Insert into active_sessions ---
            let mut sessions = active_sessions
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

            let mut i = 1;
            while sessions.contains_key(&in_session_name) {
                in_session_name = format!("{}--{}", &model_name, i);
                i += 1;
            }

            sessions.insert(in_session_name.clone(), session);

            let mut current_name = current_model_name
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;
            *current_name = Some(in_session_name.clone());

            tracing::info!("model name is {:?}", current_name);
            tracing::info!("sessions: {:?}", sessions.keys());

            Ok(Types::Message(format!(
                "Successfully loaded model session: {}",
                in_session_name
            )))
        })
    });

    // --- Event: unload ---
    plugin.register_event("unload", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();

        Box::pin(async move {
            if let Types::Message(model_name) = payload {
                let mut sessions = active_sessions
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;
                if sessions.remove(&model_name).is_some() {
                    Ok(Types::Message(format!("Unloaded model: {}", model_name)))
                } else {
                    Ok(Types::ErrorMessage(format!(
                        "No session with name '{}'",
                        model_name
                    )))
                }
            } else {
                Ok(Types::ErrorMessage(
                    "Wrong data type for 'unload'".to_string(),
                ))
            }
        })
    });

    // --- Event: get_sessions ---
    plugin.register_event("get_sessions", |_, ctx| {
        let active_sessions = ctx.active_sessions.clone();

        Box::pin(async move {
            let sessions = active_sessions
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

            let keys: Vec<String> = sessions.keys().cloned().collect();

            Ok(Types::Custom(serde_json::to_value(keys)?))
        })
    });
    // --- Event: load_session ---
    plugin.register_event("load_session", |payload, ctx| {
        // 1. Clone the Arc fields outside the async block while `ctx` is alive
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            if let Types::Message(session_name) = payload {
                // 2. Lock active_sessions to verify existence
                let sessions = active_sessions
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

                if !sessions.contains_key(&session_name) {
                    return Ok(Types::ErrorMessage(format!(
                        "Session '{}' does not exist",
                        session_name
                    )));
                }

                // 3. Lock current_model_name and update state
                let mut model_name = current_model_name
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

                if model_name.is_some() {
                    *model_name = Some(session_name.clone());
                    Ok(Types::Message(format!(
                        "Switched active session to: {}",
                        session_name
                    )))
                } else {
                    Ok(Types::ErrorMessage("No session created".to_string()))
                }
            } else {
                Ok(Types::ErrorMessage(
                    "Expected Types::Message containing session_name".to_string(),
                ))
            }
        })
    });

    plugin.register_event("enable_chat_mode", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            if !matches!(payload, Types::Trigger) {
                return Ok(Types::ErrorMessage(
                    "Invalid payload type. Expected Types::Trigger".into(),
                ));
            }

            let mut sessions = active_sessions
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;
            let default_key_lock = current_model_name
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

            let target_model = default_key_lock
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("No default model loaded in session"))?;

            if let Some(session) = sessions.get_mut(target_model) {
                session.set_chat_mode(true);
                Ok(Types::Message(format!(
                    "Chat mode enabled for model '{}'",
                    target_model
                )))
            } else {
                Ok(Types::ErrorMessage(format!(
                    "No active session found for key '{}'",
                    target_model
                )))
            }
        })
    });

    plugin.register_event("disable_chat_mode", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            if !matches!(payload, Types::Trigger) {
                return Ok(Types::ErrorMessage(
                    "Invalid payload type. Expected Types::Trigger".into(),
                ));
            }

            let mut sessions = active_sessions
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;
            let default_key_lock = current_model_name
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

            let target_model = default_key_lock
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("No default model loaded in session"))?;

            if let Some(session) = sessions.get_mut(target_model) {
                session.set_chat_mode(false);
                Ok(Types::Message(format!(
                    "Chat mode disabled for model '{}'",
                    target_model
                )))
            } else {
                Ok(Types::ErrorMessage(format!(
                    "No active session found for key '{}'",
                    target_model
                )))
            }
        })
    });
}
