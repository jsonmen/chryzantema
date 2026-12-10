use crate::ContextManager;
use crate::config;
use crate::session::{LlamaCppContext, LlamaSession, SharedSession};
use crate::utils;
use chryzantema_config::ClientConfig;
use chryzantema_error::InferenceError;
use chryzantema_petal::Petal;
use chryzantema_proto::ResolvedConfig;
use chryzantema_proto::{
    ChatMetadata, ModelContext as ProtoLlamaContext, ModelMetadata, ModelParameters, Prompt,
};
use chryzantema_types::Types;
use dashmap::DashMap;
use dashmap::mapref::entry::Entry;
use llama_cpp_2::model::LlamaModel;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

/// Resolves the active session handle without locking the session itself.
fn get_active_session_handle(
    sessions: &DashMap<String, SharedSession>,
    current_model_name: &Arc<Mutex<Option<String>>>,
) -> Result<(String, SharedSession), InferenceError> {
    let target_model = {
        let default_key = current_model_name.lock().map_err(|_| {
            InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
        })?;
        default_key
            .as_ref()
            .ok_or(InferenceError::NoActiveModel)?
            .clone()
    };

    let session_arc = sessions
        .get(&target_model)
        .map(|entry| Arc::clone(entry.value()))
        .ok_or_else(|| InferenceError::SessionNotFound(target_model.clone()))?;

    Ok((target_model, session_arc))
}

fn lock_session<'a>(
    session: &'a SharedSession,
) -> Result<MutexGuard<'a, LlamaSession>, InferenceError> {
    session
        .lock()
        .map_err(|_| InferenceError::MutexPoisoned("LlamaSession mutex poisoned".to_string()))
}

fn require_trigger(event_name: &str, payload: &Types) -> Result<(), InferenceError> {
    if matches!(payload, Types::Trigger) {
        Ok(())
    } else {
        Err(InferenceError::custom(format!(
            "Invalid payload type for '{event_name}'. Expected Types::Trigger"
        )))
    }
}

/// Ensures there is an active context session on the locked `LlamaSession`.
fn ensure_active_context(
    session_name: &str,
    session: &LlamaSession,
) -> Result<String, InferenceError> {
    let active_ctx = session.with(|fields| fields.current_context_name.clone());
    if active_ctx.trim().is_empty() {
        return Err(InferenceError::custom(format!(
            "No active context session for model '{session_name}'"
        )));
    }

    let exists = session.with(|fields| fields.contexts.contains_key(&active_ctx));
    if !exists {
        return Err(InferenceError::ContextNotFound {
            session: session_name.to_string(),
            context: active_ctx,
        });
    }

    Ok(active_ctx)
}

/// Extracts template/tool regexes briefly, then initializes ContextManager without holding locks.
async fn build_context_manager<'a>(
    session_arc: SharedSession,
    context_name: &str,
    config: Option<ResolvedConfig>,
    system_prompt: String,
    tool_allowlist: Option<Vec<String>>,
    tool_blocklist: Option<Vec<String>>,
) -> Result<ContextManager<'a>, InferenceError> {
    let (chat_template, func_regex, param_regex) = {
        let session = lock_session(&session_arc)?;
        session.with(|f| {
            (
                f.params.chat_template.clone(),
                f.params.tool_call.function_regex.clone(),
                f.params.tool_call.parameter_regex.clone(),
            )
        })
    };
    let config = match config {
        Some(conf) => match conf.values.get(config::CONTEXT_MANAGER_SETTING_KEY) {
            Some(context_manager_settings) => {
                serde_json::from_value::<ClientConfig>(context_manager_settings.clone()).unwrap()
            }
            None => serde_json::from_value::<ClientConfig>(
                config::config()
                    .unwrap()
                    .to_resolved_config()
                    .values
                    .remove(config::CONTEXT_MANAGER_SETTING_KEY)
                    .unwrap(),
            )
            .unwrap(),
        },
        None => serde_json::from_value::<ClientConfig>(
            config::config()
                .unwrap()
                .to_resolved_config()
                .values
                .remove(config::CONTEXT_MANAGER_SETTING_KEY)
                .unwrap(),
        )
        .unwrap(),
    };

    let mut context_manager = ContextManager::new(
        context_name,
        config,
        system_prompt,
        chat_template,
        func_regex,
        param_regex,
        tool_allowlist,
        tool_blocklist,
    )
    .await?;

    context_manager.init_tools().await?;
    Ok(context_manager)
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

            let prompt: Prompt = serde_json::from_value(value).map_err(InferenceError::from)?;

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &default_model_key)?;
            let result_text = {
                let mut session = lock_session(&session_arc)?;
                let _active_ctx = ensure_active_context(&session_name, &session)?;
                session.ask(prompt.role, prompt.message)?
            };

            Ok(Types::Value(serde_json::Value::String(result_text)))
        })
    });

    // --- Event: chat_load ---
    plugin.register_event("chat_load", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let default_model_key = ctx.current_model_name.clone();
        let config = ctx.config.clone();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(
                    InferenceError::custom("Expected Types::Value payload for chat_load").into(),
                );
            };

            let meta_payload: ChatMetadata =
                serde_json::from_value(value).map_err(InferenceError::from)?;

            let (_, session_arc) = get_active_session_handle(&active_sessions, &default_model_key)?;
            let system_prompt = meta_payload
                .messages
                .iter()
                .find(|m| m.role == "system")
                .map(|m| m.message.clone())
                .unwrap_or_else(|| "You are a helpful AI assistant.".to_string());

            let new_ctx_name = LlamaSession::generate_context_name();
            let context_manager = build_context_manager(
                Arc::clone(&session_arc),
                &new_ctx_name,
                config,
                system_prompt,
                meta_payload.tool_allowlist.clone(),
                meta_payload.tool_blocklist.clone(),
            )
            .await?;
            {
                let mut session = lock_session(&session_arc)?;

                let needs_context = session.with(|f| {
                    f.contexts.is_empty()
                        || f.current_context_name.trim().is_empty()
                        || !f.contexts.contains_key(&*f.current_context_name)
                });

                if needs_context {
                    session.create_context_session(new_ctx_name.clone(), context_manager)?;
                    session.with_mut(|fields| {
                        *fields.current_context_name = new_ctx_name;
                    });
                }

                session.load_chat_history(meta_payload.messages)?;
            }

            Ok(Types::Success)
        })
    });

    // --- Event: context_list ---
    plugin.register_event("context_list", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            require_trigger("context_list", &payload)?;

            let (_, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            let list = {
                let session = lock_session(&session_arc)?;
                session.list_context_sessions()
            };

            Ok(Types::Value(
                serde_json::to_value(list).map_err(InferenceError::from)?,
            ))
        })
    });

    // --- Event: context_active_get ---
    plugin.register_event("context_active_get", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            require_trigger("context_active_get", &payload)?;

            let (_, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            let active_ctx = {
                let session = lock_session(&session_arc)?;
                let name = session.with(|fields| fields.current_context_name.clone());
                if name.trim().is_empty() {
                    serde_json::Value::Null
                } else {
                    serde_json::Value::String(name)
                }
            };

            Ok(Types::Value(active_ctx))
        })
    });

    // --- Event: chat_history_get ---
    plugin.register_event("chat_history_get", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            require_trigger("chat_history_get", &payload)?;

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            let history = {
                let session = lock_session(&session_arc)?;
                let _active_ctx = ensure_active_context(&session_name, &session)?;
                session.get_current_history()?
            };

            Ok(Types::Value(
                serde_json::to_value(history).map_err(InferenceError::from)?,
            ))
        })
    });

    // --- Event: chat_history_clear ---
    plugin.register_event("chat_history_clear", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            require_trigger("chat_history_clear", &payload)?;

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            {
                let mut session = lock_session(&session_arc)?;
                let _active_ctx = ensure_active_context(&session_name, &session)?;
                session.load_chat_history(Vec::new())?;
            }

            Ok(Types::Success)
        })
    });

    // --- Event: model_load ---
    plugin.register_event("model_load", |payload, ctx| {
        let backend = ctx.backend.clone();
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value containing ModelMetadata payload",
                )
                .into());
            };

            let model_meta: ModelMetadata =
                serde_json::from_value(value).map_err(InferenceError::from)?;

            let (path_str, params) = match model_meta.params {
                ModelParameters::LlamaCpp { path, params } => (path, params),
                _ => {
                    return Err(InferenceError::custom(
                        "llama-cpp petal only supports ModelParameters::LlamaCpp",
                    )
                    .into());
                }
            };

            let model_params = utils::get_model_params(&params);
            let ctx_params = utils::get_ctx_params(&params);

            let model =
                LlamaModel::load_from_file(&backend, PathBuf::from(&path_str), &model_params)
                    .map_err(|e| InferenceError::ModelLoad {
                        path: path_str,
                        err: format!("{e}"),
                    })?;
            let sampler = utils::get_sampler(&params, &model);

            let context_name = LlamaSession::generate_context_name();
            let session = LlamaSession::new_session(
                model_meta.model_name.clone(),
                context_name,
                model,
                params,
                sampler,
                backend,
                ctx_params,
            );
            let session_arc: SharedSession = Arc::new(Mutex::new(session));

            let mut in_session_name = model_meta.model_name.clone();
            let mut i = 1;
            loop {
                match active_sessions.entry(in_session_name.clone()) {
                    Entry::Occupied(_) => {
                        in_session_name = format!("{}--{}", &model_meta.model_name, i);
                        i += 1;
                    }
                    Entry::Vacant(vacant) => {
                        vacant.insert(session_arc);
                        break;
                    }
                }
            }

            let mut current_name = current_model_name.lock().map_err(|_| {
                InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
            })?;
            *current_name = Some(in_session_name.clone());

            Ok(Types::Value(serde_json::Value::String(in_session_name)))
        })
    });

    // --- Event: model_unload ---
    plugin.register_event("model_unload", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(Value::String(model_name)) = payload else {
                return Err(InferenceError::custom(
                    "Wrong data type for 'model_unload': expected Types::Value(String)",
                )
                .into());
            };

            if active_sessions.remove(&model_name).is_none() {
                return Err(InferenceError::SessionNotFound(model_name).into());
            }

            let mut active_name = current_model_name.lock().map_err(|_| {
                InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
            })?;

            if active_name.as_deref() == Some(model_name.as_str()) {
                *active_name = active_sessions
                    .iter()
                    .next()
                    .map(|entry| entry.key().clone());
            }

            Ok(Types::Success)
        })
    });

    // --- Event: model_list ---
    plugin.register_event("model_list", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();

        Box::pin(async move {
            require_trigger("model_list", &payload)?;

            let keys: Vec<String> = active_sessions
                .iter()
                .map(|entry| entry.key().clone())
                .collect();

            Ok(Types::Value(
                serde_json::to_value(keys).map_err(InferenceError::from)?,
            ))
        })
    });

    // --- Event: model_switch ---
    plugin.register_event("model_switch", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(Value::String(session_name)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) containing session_name",
                )
                .into());
            };

            if !active_sessions.contains_key(&session_name) {
                return Err(InferenceError::SessionNotFound(session_name).into());
            }

            let mut model_name = current_model_name.lock().map_err(|_| {
                InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
            })?;

            *model_name = Some(session_name);
            Ok(Types::Success)
        })
    });

    // --- Event: model_active_get ---
    plugin.register_event("model_active_get", |payload, ctx| {
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            require_trigger("model_active_get", &payload)?;

            let active = current_model_name
                .lock()
                .map_err(|_| {
                    InferenceError::MutexPoisoned("current_model_name mutex poisoned".to_string())
                })?
                .clone()
                .map_or(Value::Null, Value::String);

            Ok(Types::Value(active))
        })
    });

    // --- Event: context_create ---
    plugin.register_event("context_create", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();
        let config = ctx.config.clone();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value containing ProtoLlamaContext payload",
                )
                .into());
            };

            let llama_ctx_meta: ProtoLlamaContext =
                serde_json::from_value(value).map_err(InferenceError::from)?;

            let (_, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;

            let name = LlamaSession::generate_context_name();
            let context_manager = build_context_manager(
                Arc::clone(&session_arc),
                &name,
                config,
                llama_ctx_meta.system_prompt,
                llama_ctx_meta.tool_allowlist,
                llama_ctx_meta.tool_blocklist,
            )
            .await?;

            let new_ctx_name = {
                let mut session = lock_session(&session_arc)?;
                session.create_context_session(name.clone(), context_manager)?;
                if session.with(|f| f.current_context_name.trim().is_empty()) {
                    session.with_mut(|f| {
                        *f.current_context_name = name.clone();
                    });
                }
                name
            };

            Ok(Types::Value(serde_json::Value::String(new_ctx_name)))
        })
    });

    // --- Event: context_create_and_switch ---
    plugin.register_event("context_create_and_switch", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();
        let config = ctx.config.clone();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value containing ProtoLlamaContext payload",
                )
                .into());
            };

            let llama_ctx_meta: ProtoLlamaContext =
                serde_json::from_value(value).map_err(InferenceError::from)?;

            let (_, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            let name = LlamaSession::generate_context_name();

            let context_manager = build_context_manager(
                Arc::clone(&session_arc),
                &name,
                config,
                llama_ctx_meta.system_prompt,
                llama_ctx_meta.tool_allowlist,
                llama_ctx_meta.tool_blocklist,
            )
            .await?;

            let new_ctx_name = {
                let mut session = lock_session(&session_arc)?;
                session.create_context_session(name.clone(), context_manager)?;
                session.with_mut(|fields| {
                    *fields.current_context_name = name.clone();
                });
                name
            };

            Ok(Types::Value(serde_json::Value::String(new_ctx_name)))
        })
    });

    // --- Event: context_switch ---
    plugin.register_event("context_switch", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(Value::String(target_ctx_name)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) containing context session name",
                )
                .into());
            };

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;

            {
                let mut session = lock_session(&session_arc)?;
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
            }

            Ok(Types::Success)
        })
    });

    // --- Event: context_delete ---
    plugin.register_event("context_delete", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(Value::String(target_ctx_name)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) containing context session name",
                )
                .into());
            };

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;

            {
                let mut session = lock_session(&session_arc)?;
                let exists = session.with(|fields| fields.contexts.contains_key(&target_ctx_name));
                if !exists {
                    return Err(InferenceError::ContextNotFound {
                        session: session_name,
                        context: target_ctx_name,
                    }
                    .into());
                }

                session.with_mut(|fields| {
                    fields.contexts.remove(&target_ctx_name);
                    if *fields.current_context_name == target_ctx_name {
                        *fields.current_context_name =
                            fields.contexts.keys().next().cloned().unwrap_or_default();
                    }
                });
            }

            Ok(Types::Success)
        })
    });

    // --- Event: chat_mode_set ---
    plugin.register_event("chat_mode_set", |payload, ctx| {
        let active_sessions = ctx.active_sessions.clone();
        let current_model_name = ctx.current_model_name.clone();

        Box::pin(async move {
            let Types::Value(Value::Bool(enabled)) = payload else {
                return Err(InferenceError::custom(
                    "Invalid payload type for 'chat_mode_set'. Expected Types::Value(Bool)",
                )
                .into());
            };

            let (_, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            {
                let mut session = lock_session(&session_arc)?;
                session.set_chat_mode(enabled);
            }

            Ok(Types::Success)
        })
    });
}
