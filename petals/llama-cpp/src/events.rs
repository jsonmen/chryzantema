use crate::session::{LlamaCppContext, LlamaSamplerSend, LlamaSession};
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
    creation_date: String,
    last_message_date: String,
    messages: Vec<ChatMsgPayload>,
}

pub fn register_events(plugin: &mut Petal<LlamaCppContext>) {
    // --- Event: ask ---
    plugin.register_event("ask", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let default_model_key = ctx.default_model_key.clone();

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
                    Ok(Types::Message(result_text))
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
        let default_model_key = ctx.default_model_key.clone();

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
        let default_model_key = ctx.default_model_key.clone();

        Box::pin(async move {
            let (model_name, model_entry) = match payload {
                Types::Custom(value) => {
                    if let Ok(wrapper) = serde_json::from_value::<LoadedModelPayload>(value.clone())
                    {
                        (wrapper.name, wrapper.entry)
                    } else if let Ok(entry) = serde_json::from_value::<ModelEntry>(value) {
                        let default_name = match &entry.meta {
                            ModelMeta::LlamaCpp { path, .. } => PathBuf::from(path)
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("llama_model")
                                .to_string(),
                            _ => "llama_model".to_string(),
                        };
                        (default_name, entry)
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

            let mut default_key = default_model_key
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;
            if default_key.is_none() {
                *default_key = Some(model_name.clone());
            }

            let mut in_session_name = model_name.clone();
            let model_params = params.get_model_params();
            let ctx_params = params.get_ctx_params();
            let sampler = LlamaSamplerSend(params.get_sampler());
            let template = LlamaChatTemplate::new(&params.chat_template)?;

            let model =
                LlamaModel::load_from_file(&backend, PathBuf::from(&path_str), &model_params)?;

            let session = LlamaSession::new_session(
                model_name.clone(),
                model,
                model_entry.system_prompt,
                params,
                sampler,
                template,
                backend,
                ctx_params,
            );

            let mut sessions = active_sessions
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

            let mut i = 1;
            while sessions.contains_key(&in_session_name) {
                in_session_name = format!("{}--{}", &model_name, i);
                i += 1;
            }

            sessions.insert(in_session_name.clone(), session);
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

    // --- Event: get_models ---
    plugin.register_event("get_models", |_, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let default_model_key = ctx.default_model_key.clone();

        Box::pin(async move {
            let sessions = active_sessions
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;
            let default_key = default_model_key
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

            if sessions.is_empty() {
                return Ok(Types::ErrorMessage("No active models loaded".to_string()));
            }

            let formatted_entries: Vec<(String, String)> = sessions
                .iter()
                .map(|(k, v)| {
                    let mut display_key = k.to_string();
                    if Some(k) == default_key.as_ref() {
                        display_key.push_str(" (default)");
                    }
                    (display_key, v.borrow_model_name().clone())
                })
                .collect();

            let max_key_len = formatted_entries
                .iter()
                .map(|(k, _)| k.len())
                .max()
                .unwrap_or(0)
                .max("In-session name".len());

            let mut output = String::new();
            output.push_str(&format!(
                "{:width$} | {}\n",
                "In-session name",
                "Model name",
                width = max_key_len
            ));
            output.push_str(&"-".repeat(max_key_len));
            output.push_str("-+-");
            output.push_str(&"-".repeat("Model name".len()));
            output.push('\n');

            for (k, v) in formatted_entries {
                output.push_str(&format!("{:width$} | {}\n", k, v, width = max_key_len));
            }

            Ok(Types::Message(output))
        })
    });

    plugin.register_event("toggle_chat_mode", |_, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let default_model_key = ctx.default_model_key.clone();

        Box::pin(async move {
            let mut sessions = active_sessions
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;
            let default_key_lock = default_model_key
                .lock()
                .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

            let target_model = default_key_lock
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("No default model loaded in session"))?;

            // 2. Locate session and toggle state
            if let Some(session) = sessions.get_mut(target_model) {
                let new_state = session.toggle_chat_mode();
                let status_msg = if new_state {
                    format!("Chat mode enabled for model '{}'", target_model)
                } else {
                    format!("Chat mode disabled for model '{}'", target_model)
                };
                Ok(Types::Message(status_msg))
            } else {
                Ok(Types::ErrorMessage(format!(
                    "No active session found for key '{}'",
                    target_model
                )))
            }
        })
    });
}
