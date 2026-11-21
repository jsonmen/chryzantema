use crate::ContextManager;
use crate::session::{LlamaCppContext, LlamaSession};
use crate::utils;
use chryzantema_error::InferenceError;
use chryzantema_petal::Petal;
use chryzantema_proto::{
    ChatMetadata, LlamaContext as ProtoLlamaContext, ModelMetadata, ModelParameters, Prompt,
};
use chryzantema_types::Types;
use llama_cpp_2::model::LlamaModel;
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Helper to lock sessions and get the active session mutably
fn get_active_session_mut<'a>(
    sessions: &'a mut std::collections::HashMap<String, LlamaSession>,
    current_model_name: &Arc<Mutex<Option<String>>>,
) -> Result<&'a mut LlamaSession, InferenceError> {
    let default_key = current_model_name.lock().map_err(|_| {
        InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
    })?;
    let target_model = default_key.as_ref().ok_or(InferenceError::NoActiveModel)?;

    sessions
        .get_mut(target_model)
        .ok_or_else(|| InferenceError::SessionNotFound(target_model.clone()))
}

pub fn register_events(plugin: &mut Petal<LlamaCppContext>) {
    // --- Event: ask ---
    plugin.register_event("ask", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let default_model_key = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(InferenceError::custom(
                    "Wrong data type for 'ask': expected Types::Value",
                )
                .into());
            };

            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;
            let prompt: Prompt =
                serde_json::from_value(value).map_err(|e| InferenceError::from(e))?;

            let session = get_active_session_mut(&mut sessions, &default_model_key)?;
            let result_text = session.ask(prompt.role, prompt.message)?;
            Ok(Types::Value(json!({ "response": result_text })))
        })
    });

    // --- Event: load_chat ---
    plugin.register_event("load_chat", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let default_model_key = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(
                    InferenceError::custom("Expected Types::Value payload for load_chat").into(),
                );
            };

            let meta_payload: ChatMetadata =
                serde_json::from_value(value).map_err(|e| InferenceError::from(e))?;

            // 1. Extract session template parameters in a short-lived block (drops mutex immediately)
            let (chat_template, func_regex, param_regex) = {
                let sessions = active_sessions.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
                })?;
                let default_key = default_model_key.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
                })?;
                let target_model = default_key.as_ref().ok_or(InferenceError::NoActiveModel)?;
                let session = sessions
                    .get(target_model)
                    .ok_or_else(|| InferenceError::SessionNotFound(target_model.clone()))?;

                session.with(|f| {
                    (
                        f.params.chat_template.clone(),
                        f.params.tool_call.function_regex.clone(),
                        f.params.tool_call.parameter_regex.clone(),
                    )
                })
            };

            // 2. Extract system prompt, allowlist, and blocklist from payload metadata
            let system_prompt = meta_payload
                .messages
                .iter()
                .find(|m| m.role == "system")
                .map(|m| m.message.clone())
                .unwrap_or_else(|| "You are a helpful AI assistant.".to_string());

            let tool_allowlist = meta_payload.tool_allowlist.clone();
            let tool_blocklist = meta_payload.tool_blocklist.clone();

            // 3. Perform async ContextManager creation without holding any locks
            let mut context_manager = ContextManager::new(
                system_prompt,
                chat_template,
                func_regex,
                param_regex,
                tool_allowlist,
                tool_blocklist,
            )
            .await?;

            context_manager.init_tools().await?;

            // 4. Re-lock sessions briefly to create context session and load history
            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;

            let session = get_active_session_mut(&mut sessions, &default_model_key)?;

            let needs_context = session.with(|f| {
                f.contexts.is_empty() || !f.contexts.contains_key(&*f.current_context_name)
            });

            if needs_context {
                let new_ctx_name = LlamaSession::generate_context_name();
                session.create_context_session(new_ctx_name.clone(), context_manager)?;
                session.with_mut(|fields| {
                    *fields.current_context_name = new_ctx_name;
                });
            }

            session.load_chat_history(meta_payload.messages)?;

            Ok(Types::Success)
        })
    });

    // --- Event: list_context_sessions ---
    plugin.register_event("list_context_sessions", |_, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;

            let session = get_active_session_mut(&mut sessions, &current_model_name)?;
            let list = session.list_context_sessions();

            Ok(Types::Value(
                serde_json::to_value(list).map_err(|e| InferenceError::from(e))?,
            ))
        })
    });

    // --- Event: get_history ---
    plugin.register_event("get_history", |_, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;

            let session = get_active_session_mut(&mut sessions, &current_model_name)?;
            let history = session.get_current_history()?;

            Ok(Types::Value(
                serde_json::to_value(history).map_err(|e| InferenceError::from(e))?,
            ))
        })
    });

    // --- Event: load ---
    plugin.register_event("load", |payload, ctx| {
        let backend = ctx.backend.clone();
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value containing ModelEntry payload",
                )
                .into());
            };

            let model_meta: ModelMetadata =
                serde_json::from_value(value).map_err(|e| InferenceError::from(e))?;

            let (path_str, params) = match model_meta.params {
                ModelParameters::LlamaCpp { path, params } => (path, params),
                _ => {
                    return Err(InferenceError::custom(
                        "llama-cpp petal only supports ModelMeta::LlamaCpp",
                    )
                    .into());
                }
            };

            let mut in_session_name = model_meta.model_name.clone();
            let model_params = utils::get_model_params(&params);
            let ctx_params = utils::get_ctx_params(&params);
            let sampler = utils::get_sampler(&params);

            let model =
                LlamaModel::load_from_file(&backend, PathBuf::from(&path_str), &model_params)
                    .map_err(|e| InferenceError::ModelLoad {
                        path: path_str,
                        source: e,
                    })?;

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

            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;

            let mut i = 1;
            while sessions.contains_key(&in_session_name) {
                in_session_name = format!("{}--{}", &model_meta.model_name, i);
                i += 1;
            }

            sessions.insert(in_session_name.clone(), session);

            let mut current_name = current_model_name.lock().map_err(|_| {
                InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
            })?;
            *current_name = Some(in_session_name.clone());

            Ok(Types::Success)
        })
    });

    // --- Event: unload ---
    plugin.register_event("unload", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();

        Box::pin(async move {
            // `Types::Message(String)` was removed; model name now arrives as a JSON string.
            let Types::Value(serde_json::Value::String(model_name)) = payload else {
                return Err(InferenceError::custom(
                    "Wrong data type for 'unload': expected Types::Value(String)",
                )
                .into());
            };

            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;

            if sessions.remove(&model_name).is_some() {
                Ok(Types::Success)
            } else {
                Err(InferenceError::SessionNotFound(model_name).into())
            }
        })
    });

    // --- Event: get_sessions ---
    plugin.register_event("get_sessions", |_, ctx| {
        let active_sessions = ctx.active_sessions.clone();

        Box::pin(async move {
            let sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;

            let keys: Vec<String> = sessions.keys().cloned().collect();

            Ok(Types::Value(
                serde_json::to_value(keys).map_err(|e| InferenceError::from(e))?,
            ))
        })
    });

    // --- Event: load_session ---
    plugin.register_event("load_session", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(serde_json::Value::String(session_name)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) containing session_name",
                )
                .into());
            };

            let sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;

            if !sessions.contains_key(&session_name) {
                return Err(InferenceError::SessionNotFound(session_name).into());
            }

            let mut model_name = current_model_name.lock().map_err(|_| {
                InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
            })?;

            *model_name = Some(session_name.clone());
            Ok(Types::Success)
        })
    });

    // --- Event: create_context_session ---
    plugin.register_event("create_context_session", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value containing LlamaContext payload",
                )
                .into());
            };

            let llama_ctx_meta: ProtoLlamaContext =
                serde_json::from_value(value).map_err(|e| InferenceError::from(e))?;

            // 1. Extract session parameters inside a brief inner block so the MutexGuard drops
            let (chat_template, func_regex, param_regex) = {
                let sessions = active_sessions.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
                })?;
                let default_key = current_model_name.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
                })?;
                let target_model = default_key.as_ref().ok_or(InferenceError::NoActiveModel)?;
                let session = sessions
                    .get(target_model)
                    .ok_or_else(|| InferenceError::SessionNotFound(target_model.clone()))?;

                session.with(|f| {
                    (
                        f.params.chat_template.clone(),
                        f.params.tool_call.function_regex.clone(),
                        f.params.tool_call.parameter_regex.clone(),
                    )
                })
            };

            // 2. Async initialization without holding any mutex locks across `.await`
            let mut context_manager = ContextManager::new(
                llama_ctx_meta.system_prompt,
                chat_template,
                func_regex,
                param_regex,
                llama_ctx_meta.tool_allowlist,
                llama_ctx_meta.tool_blocklist,
            )
            .await?;

            context_manager.init_tools().await?;

            // 3. Re-lock sessions briefly to insert the new context session
            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;
            let session = get_active_session_mut(&mut sessions, &current_model_name)?;

            let new_ctx_name = LlamaSession::generate_context_name();
            session.create_context_session(new_ctx_name.clone(), context_manager)?;

            Ok(Types::Success)
        })
    });

    // --- Event: create_context_session_and_switch ---
    plugin.register_event("create_context_session_and_switch", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value containing LlamaContext payload",
                )
                .into());
            };

            let llama_ctx_meta: ProtoLlamaContext =
                serde_json::from_value(value).map_err(|e| InferenceError::from(e))?;

            // 1. Extract session parameters and drop lock immediately
            let (chat_template, func_regex, param_regex) = {
                let sessions = active_sessions.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
                })?;
                let default_key = current_model_name.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
                })?;
                let target_model = default_key.as_ref().ok_or(InferenceError::NoActiveModel)?;
                let session = sessions
                    .get(target_model)
                    .ok_or_else(|| InferenceError::SessionNotFound(target_model.clone()))?;

                session.with(|f| {
                    (
                        f.params.chat_template.clone(),
                        f.params.tool_call.function_regex.clone(),
                        f.params.tool_call.parameter_regex.clone(),
                    )
                })
            };

            // 2. Perform async tool initialization cleanly
            let mut context_manager = ContextManager::new(
                llama_ctx_meta.system_prompt,
                chat_template,
                func_regex,
                param_regex,
                llama_ctx_meta.tool_allowlist,
                llama_ctx_meta.tool_blocklist,
            )
            .await?;

            context_manager.init_tools().await?;

            // 3. Re-lock and mutate session state
            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;
            let session = get_active_session_mut(&mut sessions, &current_model_name)?;

            let new_ctx_name = LlamaSession::generate_context_name();
            session.create_context_session(new_ctx_name.clone(), context_manager)?;

            session.with_mut(|fields| {
                *fields.current_context_name = new_ctx_name.clone();
            });

            Ok(Types::Success)
        })
    });

    // --- Event: switch_context_session ---
    plugin.register_event("switch_context_session", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(serde_json::Value::String(target_ctx_name)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) containing context session name",
                )
                .into());
            };

            // Resolve current session name up front so we can build a proper
            // ContextNotFound { session, context } error if needed.
            let session_name = {
                let guard = current_model_name.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
                })?;
                guard.as_ref().ok_or(InferenceError::NoActiveModel)?.clone()
            };

            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;

            let session = sessions
                .get_mut(&session_name)
                .ok_or_else(|| InferenceError::SessionNotFound(session_name.clone()))?;

            let context_exists =
                session.with(|fields| fields.contexts.contains_key(&target_ctx_name));

            if !context_exists {
                return Err(InferenceError::ContextNotFound {
                    session: session_name,
                    context: target_ctx_name,
                }
                .into());
            }

            session.with_mut(|fields| {
                *fields.current_context_name = target_ctx_name;
            });

            Ok(Types::Success)
        })
    });

    // --- Event: enable_chat_mode ---
    plugin.register_event("enable_chat_mode", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            if !matches!(payload, Types::Trigger) {
                return Err(InferenceError::custom(
                    "Invalid payload type. Expected Types::Trigger",
                )
                .into());
            }

            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;

            let session = get_active_session_mut(&mut sessions, &current_model_name)?;
            session.set_chat_mode(true);

            Ok(Types::Success)
        })
    });

    // --- Event: disable_chat_mode ---
    plugin.register_event("disable_chat_mode", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            if !matches!(payload, Types::Trigger) {
                return Err(InferenceError::custom(
                    "Invalid payload type. Expected Types::Trigger",
                )
                .into());
            }

            let mut sessions = active_sessions.lock().map_err(|_| {
                InferenceError::MutexPoisoned("active_sessions mutex poisoned".to_string())
            })?;

            let session = get_active_session_mut(&mut sessions, &current_model_name)?;
            session.set_chat_mode(false);

            Ok(Types::Success)
        })
    });
}
