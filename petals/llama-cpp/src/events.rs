use crate::ContextManager;
use crate::session::{LlamaCppContext, LlamaSession};
use crate::utils;
use chryzantema_petal::Petal;
use chryzantema_proto::{
    ChatMetadata, LlamaContext as ProtoLlamaContext, ModelMetadata, ModelParameters,
};
use chryzantema_types::Types;
use llama_cpp_2::model::LlamaModel;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Helper to lock sessions and get the active session mutably
fn get_active_session_mut<'a>(
    sessions: &'a mut std::collections::HashMap<String, LlamaSession>,
    current_model_name: &Arc<Mutex<Option<String>>>,
) -> anyhow::Result<&'a mut LlamaSession> {
    let default_key = current_model_name
        .lock()
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    let target_model = default_key
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("No default model loaded in session"))?;

    sessions
        .get_mut(target_model)
        .ok_or_else(|| anyhow::anyhow!("No active session found for key '{}'", target_model))
}

pub fn register_events(plugin: &mut Petal<LlamaCppContext>) {
    // --- Event: ask ---
    plugin.register_event("ask", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let default_model_key = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::ChatMessage { role, message } = payload else {
                return Ok(Types::ErrorMessage("Wrong data type for 'ask'".to_string()));
            };

            let mut sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            match get_active_session_mut(&mut sessions, &default_model_key) {
                Ok(session) => {
                    let result_text = session.ask(role, message)?;
                    Ok(Types::Message(result_text))
                }
                Err(err) => Ok(Types::ErrorMessage(err.to_string())),
            }
        })
    });

    // --- Event: load_chat (with automatic context session creation & metadata extraction) ---
    plugin.register_event("load_chat", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let default_model_key = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Custom(value) = payload else {
                return Ok(Types::ErrorMessage(
                    "Expected Types::Custom payload for load_chat".to_string(),
                ));
            };

            // Assuming ChatMetaPayload/ChatMetadata contains these optional fields
            let meta_payload: ChatMetadata = match serde_json::from_value(value) {
                Ok(parsed) => parsed,
                Err(e) => {
                    return Ok(Types::ErrorMessage(format!(
                        "Failed to parse ChatMetadata payload: {:?}",
                        e
                    )));
                }
            };

            // 1. Extract session template parameters in a short-lived block (drops mutex immediately)
            let (chat_template, func_regex, param_regex) = {
                let sessions = active_sessions
                    .lock()
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                let default_key = default_model_key
                    .lock()
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                let target_model = default_key
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("No default model loaded"))?;
                let session = sessions
                    .get(target_model)
                    .ok_or_else(|| anyhow::anyhow!("Session not found"))?;

                session.with(|f| {
                    (
                        f.params.chat_template.clone(),
                        f.params.tool_call.function_regex.clone(),
                        f.params.tool_call.parameter_regex.clone(),
                    )
                })
            }; // All mutex guards dropped here safely before any .await

            // 2. Extract system prompt, allowlist, and blocklist from payload metadata
            let system_prompt = meta_payload
                .messages
                .iter()
                .find(|m| m.role == "system")
                .map(|m| m.message.clone())
                .unwrap_or_else(|| "You are a helpful AI assistant.".to_string());

            let tool_allowlist = meta_payload.tool_allowlist.clone();
            let tool_blocklist = meta_payload.tool_blocklist.clone();

            // 3. Perform asynchronous ContextManager creation and tool initialization without holding any locks
            let mut context_manager = ContextManager::new(
                system_prompt,
                chat_template,
                func_regex,
                param_regex,
                tool_allowlist,
                tool_blocklist,
            )
            .await
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            if let Err(e) = context_manager.init_tools().await {
                return Ok(Types::ErrorMessage(format!(
                    "Failed to initialize tools for context manager: {}",
                    e
                )));
            }

            // 4. Re-lock sessions briefly to create context session and load history
            let mut sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            let session = get_active_session_mut(&mut sessions, &default_model_key)?;

            // Check if active context session exists; if not, automatically create one
            let needs_context = session.with(|f| {
                f.contexts.is_empty() || !f.contexts.contains_key(&*f.current_context_name)
            });

            if needs_context {
                let new_ctx_name = LlamaSession::generate_context_name();
                session.create_context_session(new_ctx_name.clone(), context_manager)?;
                session.with_mut(|fields| {
                    *fields.current_context_name = new_ctx_name;
                });
            } else {
                // If context already exists, assign the new context_manager or update it if needed
                // (Alternatively, you can create a dedicated context session for this chat id)
            }

            session.load_chat_history(meta_payload.messages)?;

            Ok(Types::Message(format!(
                "Successfully loaded chat '{}' into active session",
                meta_payload.title
            )))
        })
    });

    // --- Event: list_context_sessions ---
    plugin.register_event("list_context_sessions", |_, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let mut sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            let session = get_active_session_mut(&mut sessions, &current_model_name)?;
            let list = session.list_context_sessions();

            Ok(Types::Custom(serde_json::to_value(list)?))
        })
    });

    // --- Event: get_history ---
    plugin.register_event("get_history", |_, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let mut sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            let session = get_active_session_mut(&mut sessions, &current_model_name)?;
            let history = session.get_current_history()?;

            Ok(Types::Custom(serde_json::to_value(history)?))
        })
    });

    // --- Event: load ---
    plugin.register_event("load", |payload, ctx| {
        let backend = ctx.backend.clone();
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Custom(value) = payload else {
                return Ok(Types::ErrorMessage(
                    "Expected Types::Custom containing ModelEntry payload".to_string(),
                ));
            };

            let model_meta = match serde_json::from_value::<ModelMetadata>(value) {
                Ok(meta) => meta,
                Err(_) => {
                    return Ok(Types::ErrorMessage(
                        "Failed to deserialize ModelEntry from custom payload".to_string(),
                    ));
                }
            };

            let (path_str, params) = match model_meta.params {
                ModelParameters::LlamaCpp { path, params } => (path, params),
                _ => {
                    return Ok(Types::ErrorMessage(
                        "llama-cpp petal only supports ModelMeta::LlamaCpp".to_string(),
                    ));
                }
            };

            let mut in_session_name = model_meta.model_name.clone();
            let model_params = utils::get_model_params(&params);
            let ctx_params = utils::get_ctx_params(&params);
            let sampler = utils::get_sampler(&params);

            let model =
                LlamaModel::load_from_file(&backend, PathBuf::from(&path_str), &model_params)?;

            let context_name = LlamaSession::generate_context_name();
            let session = LlamaSession::new_session(
                model_meta.model_name.clone(),
                context_name.clone(),
                model,
                params,
                sampler,
                backend,
                ctx_params,
            );

            let mut sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            let mut i = 1;
            while sessions.contains_key(&in_session_name) {
                in_session_name = format!("{}--{}", &model_meta.model_name, i);
                i += 1;
            }

            sessions.insert(in_session_name.clone(), session);

            let mut current_name = current_model_name
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            *current_name = Some(in_session_name.clone());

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
            let Types::Message(model_name) = payload else {
                return Ok(Types::ErrorMessage(
                    "Wrong data type for 'unload'".to_string(),
                ));
            };

            let mut sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            if sessions.remove(&model_name).is_some() {
                Ok(Types::Message(format!("Unloaded model: {}", model_name)))
            } else {
                Ok(Types::ErrorMessage(format!(
                    "No session with name '{}'",
                    model_name
                )))
            }
        })
    });

    // --- Event: get_sessions ---
    plugin.register_event("get_sessions", |_, ctx| {
        let active_sessions = ctx.active_sessions.clone();

        Box::pin(async move {
            let sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            let keys: Vec<String> = sessions.keys().cloned().collect();

            Ok(Types::Custom(serde_json::to_value(keys)?))
        })
    });

    // --- Event: load_session ---
    plugin.register_event("load_session", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Message(session_name) = payload else {
                return Ok(Types::ErrorMessage(
                    "Expected Types::Message containing session_name".to_string(),
                ));
            };

            let sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            if !sessions.contains_key(&session_name) {
                return Ok(Types::ErrorMessage(format!(
                    "Session '{}' does not exist",
                    session_name
                )));
            }

            let mut model_name = current_model_name
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            *model_name = Some(session_name.clone());
            Ok(Types::Message(format!(
                "Switched active session to: {}",
                session_name
            )))
        })
    });

    // --- Event: create_context_session ---
    plugin.register_event("create_context_session", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Custom(value) = payload else {
                return Ok(Types::ErrorMessage(
                    "Expected Types::Custom containing LlamaContext payload".to_string(),
                ));
            };

            let llama_ctx_meta: ProtoLlamaContext = match serde_json::from_value(value) {
                Ok(meta) => meta,
                Err(e) => {
                    return Ok(Types::ErrorMessage(format!(
                        "Failed to deserialize LlamaContext payload: {:?}",
                        e
                    )));
                }
            };

            // 1. Extract session parameters inside a brief inner block so the MutexGuard drops immediately
            let (chat_template, func_regex, param_regex) = {
                let sessions = active_sessions
                    .lock()
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                let default_key = current_model_name
                    .lock()
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                let target_model = default_key
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("No default model loaded in session"))?;
                let session = sessions.get(target_model).ok_or_else(|| {
                    anyhow::anyhow!("No active session found for key '{}'", target_model)
                })?;

                session.with(|f| {
                    (
                        f.params.chat_template.clone(),
                        f.params.tool_call.function_regex.clone(),
                        f.params.tool_call.parameter_regex.clone(),
                    )
                })
            }; // MutexGuard is dropped here, safely out of async `.await` scope!

            // 2. Perform asynchronous initialization without holding any mutex locks across `.await`
            let mut context_manager = match ContextManager::new(
                llama_ctx_meta.system_prompt,
                chat_template,
                func_regex,
                param_regex,
                llama_ctx_meta.tool_allowlist,
                llama_ctx_meta.tool_blocklist,
            )
            .await
            {
                Ok(cm) => cm,
                Err(e) => {
                    return Ok(Types::ErrorMessage(format!(
                        "Failed to initialize ContextManager: {}",
                        e
                    )));
                }
            };

            if let Err(e) = context_manager.init_tools().await {
                return Ok(Types::ErrorMessage(format!(
                    "Failed to initialize tools for context manager: {}",
                    e
                )));
            }

            // 3. Re-lock sessions briefly to insert the new context session
            let mut sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            let session = get_active_session_mut(&mut sessions, &current_model_name)?;

            let new_ctx_name = LlamaSession::generate_context_name();
            session.create_context_session(new_ctx_name.clone(), context_manager)?;

            Ok(Types::Message(format!(
                "Successfully created context session: {}",
                new_ctx_name
            )))
        })
    });

    // --- Event: create_context_session_and_switch ---
    plugin.register_event("create_context_session_and_switch", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Custom(value) = payload else {
                return Ok(Types::ErrorMessage(
                    "Expected Types::Custom containing LlamaContext payload".to_string(),
                ));
            };

            let llama_ctx_meta: ProtoLlamaContext = match serde_json::from_value(value) {
                Ok(meta) => meta,
                Err(e) => {
                    return Ok(Types::ErrorMessage(format!(
                        "Failed to deserialize LlamaContext payload: {:?}",
                        e
                    )));
                }
            };

            // 1. Extract session parameters and drop lock immediately
            let (chat_template, func_regex, param_regex) = {
                let sessions = active_sessions
                    .lock()
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                let default_key = current_model_name
                    .lock()
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                let target_model = default_key
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("No default model loaded in session"))?;
                let session = sessions.get(target_model).ok_or_else(|| {
                    anyhow::anyhow!("No active session found for key '{}'", target_model)
                })?;

                session.with(|f| {
                    (
                        f.params.chat_template.clone(),
                        f.params.tool_call.function_regex.clone(),
                        f.params.tool_call.parameter_regex.clone(),
                    )
                })
            };

            // 2. Perform async tool initialization cleanly
            let mut context_manager = match ContextManager::new(
                llama_ctx_meta.system_prompt,
                chat_template,
                func_regex,
                param_regex,
                llama_ctx_meta.tool_allowlist,
                llama_ctx_meta.tool_blocklist,
            )
            .await
            {
                Ok(cm) => cm,
                Err(e) => {
                    return Ok(Types::ErrorMessage(format!(
                        "Failed to initialize ContextManager: {}",
                        e
                    )));
                }
            };

            if let Err(e) = context_manager.init_tools().await {
                return Ok(Types::ErrorMessage(format!(
                    "Failed to initialize tools for context manager: {}",
                    e
                )));
            }

            // 3. Re-lock and mutate session state
            let mut sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            let session = get_active_session_mut(&mut sessions, &current_model_name)?;

            let new_ctx_name = LlamaSession::generate_context_name();
            session.create_context_session(new_ctx_name.clone(), context_manager)?;

            session.with_mut(|fields| {
                *fields.current_context_name = new_ctx_name.clone();
            });

            Ok(Types::Message(format!(
                "Created and switched to context session: {}",
                new_ctx_name
            )))
        })
    });

    // --- Event: switch_context_session ---
    plugin.register_event("switch_context_session", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Message(target_ctx_name) = payload else {
                return Ok(Types::ErrorMessage(
                    "Expected Types::Message containing context session name".to_string(),
                ));
            };

            let mut sessions = active_sessions
                .lock()
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            let session = get_active_session_mut(&mut sessions, &current_model_name)?;

            let context_exists =
                session.with(|fields| fields.contexts.contains_key(&target_ctx_name));

            if !context_exists {
                return Ok(Types::ErrorMessage(format!(
                    "Context session '{}' does not exist in current session",
                    target_ctx_name
                )));
            }

            session.with_mut(|fields| {
                *fields.current_context_name = target_ctx_name.clone();
            });

            Ok(Types::Message(format!(
                "Switched context session to: {}",
                target_ctx_name
            )))
        })
    });

    // --- Event: enable_chat_mode ---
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
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            let session = get_active_session_mut(&mut sessions, &current_model_name)?;
            session.set_chat_mode(true);

            let target_model = current_model_name.lock().unwrap();
            Ok(Types::Message(format!(
                "Chat mode enabled for model '{}'",
                target_model.as_deref().unwrap_or_default()
            )))
        })
    });

    // --- Event: disable_chat_mode ---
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
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;

            let session = get_active_session_mut(&mut sessions, &current_model_name)?;
            session.set_chat_mode(false);

            let target_model = current_model_name.lock().unwrap();
            Ok(Types::Message(format!(
                "Chat mode disabled for model '{}'",
                target_model.as_deref().unwrap_or_default()
            )))
        })
    });
}
