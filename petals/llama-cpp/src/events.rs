use crate::ContextManager;
use crate::config;
use crate::session::{LlamaCppContext, LlamaSession, SharedSession};
use crate::utils;
use arc_swap::ArcSwap;
use chryzantema_config::ClientConfig;
use chryzantema_error::InferenceError;
use chryzantema_petal::Petal;
use chryzantema_proto::{
    ChatMetadata, ModelContext as ProtoLlamaContext, ModelMetadata, ModelParameters, Prompt,
    ResolvedConfig, ToolSettings,
};
use chryzantema_types::Types;
use dashmap::DashMap;
use dashmap::mapref::entry::Entry;
use llama_cpp_2::model::LlamaModel;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

/// Snapshots the active session name and handle via `ArcSwap` + `DashMap`.
fn get_active_session_handle(
    sessions: &DashMap<String, SharedSession>,
    current_model_name: &Arc<ArcSwap<Option<String>>>,
) -> Result<(String, SharedSession), InferenceError> {
    let target_model = (**current_model_name.load())
        .clone()
        .ok_or(InferenceError::NoActiveModel)?;

    let session_arc = sessions
        .get(&target_model)
        .map(|entry| Arc::clone(entry.value()))
        .ok_or_else(|| InferenceError::SessionNotFound(target_model.clone()))?;

    Ok((target_model, session_arc))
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

/// Snapshots the active context name via `ArcSwap` and verifies it exists in `contexts`.
fn ensure_active_context(
    session_name: &str,
    session: &LlamaSession,
) -> Result<String, InferenceError> {
    let active_ctx = session.snapshot_current_context_name();
    if active_ctx.trim().is_empty() {
        return Err(InferenceError::custom(format!(
            "No active context session for model '{session_name}'"
        )));
    }

    let exists = {
        let guard = session.inner.lock().map_err(|_| {
            InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
        })?;
        guard.with(|fields| fields.contexts.contains_key(&active_ctx))
    };

    if !exists {
        return Err(InferenceError::ContextNotFound {
            session: session_name.to_string(),
            context: active_ctx,
        });
    }

    Ok(active_ctx)
}

fn resolve_session_defaults(
    session_arc: &SharedSession,
) -> Result<(String, ToolSettings), InferenceError> {
    let guard = session_arc
        .inner
        .lock()
        .map_err(|_| InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into()))?;
    Ok(guard.with(|f| {
        (
            f.default_system_prompt.clone(),
            f.default_tool_settings.clone(),
        )
    }))
}

fn resolve_model_context_input(
    event_name: &str,
    payload: Types,
    session_arc: &SharedSession,
) -> Result<(String, ToolSettings), InferenceError> {
    match payload {
        Types::Value(Value::Null) => resolve_session_defaults(session_arc),
        Types::Value(value) => {
            let llama_ctx_meta: ProtoLlamaContext =
                serde_json::from_value(value).map_err(InferenceError::from)?;
            Ok((llama_ctx_meta.system_prompt, llama_ctx_meta.tool_settings))
        }
        _ => Err(InferenceError::custom(format!(
            "Expected Types::Value (ModelContext or Null) for '{event_name}'"
        ))),
    }
}

async fn build_context_manager<'a>(
    session_arc: SharedSession,
    context_name: &str,
    config: Option<ResolvedConfig>,
    system_prompt: String,
    tool_settings: ToolSettings,
) -> Result<ContextManager<'a>, InferenceError> {
    let (chat_template, func_regex, param_regex) = {
        let guard = session_arc.inner.lock().map_err(|_| {
            InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
        })?;
        guard.with(|f| {
            (
                f.params.chat_template.clone(),
                f.params.tool_call.function_regex.clone(),
                f.params.tool_call.parameter_regex.clone(),
            )
        })
    };

    let client_config: ClientConfig = match config {
        Some(conf) => match conf.values.get(config::CONTEXT_MANAGER_SETTING_KEY) {
            Some(context_manager_settings) => {
                serde_json::from_value(context_manager_settings.clone()).unwrap()
            }
            None => serde_json::from_value(
                config::config()
                    .unwrap()
                    .to_resolved_config()
                    .values
                    .remove(config::CONTEXT_MANAGER_SETTING_KEY)
                    .unwrap(),
            )
            .unwrap(),
        },
        None => serde_json::from_value(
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
        client_config,
        system_prompt,
        chat_template,
        func_regex,
        param_regex,
        tool_settings,
    )
    .await?;

    context_manager.init_tools().await?;
    Ok(context_manager)
}

pub fn register_events(plugin: &mut Petal<LlamaCppContext>) {
    // --- Event: ask ---
    plugin.register_event("ask", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let default_model_key = Arc::clone(&ctx.current_model_name);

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
            let target_ctx = ensure_active_context(&session_name, &session_arc)?;

            let result_text =
                session_arc.ask_in_context(&target_ctx, prompt.role, prompt.message)?;

            Ok(Types::Value(serde_json::Value::String(result_text)))
        })
    });

    // --- Event: chat_load ---
    plugin.register_event("chat_load", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let default_model_key = Arc::clone(&ctx.current_model_name);
        let config = ctx.config.clone();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(
                    InferenceError::custom("Expected Types::Value payload for chat_load").into(),
                );
            };

            let meta_payload: ChatMetadata =
                serde_json::from_value(value).map_err(InferenceError::from)?;

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &default_model_key)?;
            let (default_prompt, default_tools) = resolve_session_defaults(&session_arc)?;
            let system_prompt = meta_payload
                .messages
                .iter()
                .find(|m| m.role == "system")
                .map(|m| m.message.clone())
                .unwrap_or(default_prompt);

            let new_ctx_name = LlamaSession::generate_context_name();
            let context_manager = build_context_manager(
                Arc::clone(&session_arc),
                &new_ctx_name,
                config,
                system_prompt,
                default_tools,
            )
            .await?;

            let current_ctx = session_arc.snapshot_current_context_name();
            let needs_context = {
                let guard = session_arc.inner.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
                })?;
                guard.with(|f| {
                    f.contexts.is_empty()
                        || current_ctx.trim().is_empty()
                        || !f.contexts.contains_key(&current_ctx)
                })
            };

            let target_ctx = if needs_context {
                session_arc.create_context_session(new_ctx_name.clone(), context_manager)?;
                session_arc.set_current_context_name(new_ctx_name.clone());
                new_ctx_name
            } else {
                let mut guard = session_arc.inner.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
                })?;
                guard.with_mut(|f| {
                    if let Some(existing) = f.contexts.get_mut(&current_ctx) {
                        existing.context_manager = context_manager;
                    }
                });
                current_ctx
            };

            let _ = session_name;
            session_arc.load_chat_history_in_context(&target_ctx, meta_payload.messages)?;

            Ok(Types::Success)
        })
    });

    // --- Event: context_list ---
    plugin.register_event("context_list", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            require_trigger("context_list", &payload)?;

            let (_, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            let list = session_arc.list_context_sessions()?;

            Ok(Types::Value(
                serde_json::to_value(list).map_err(InferenceError::from)?,
            ))
        })
    });

    // --- Event: context_active_get ---
    plugin.register_event("context_active_get", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            require_trigger("context_active_get", &payload)?;

            let (_, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            let name = session_arc.snapshot_current_context_name();
            let active_ctx = if name.trim().is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::Value::String(name)
            };

            Ok(Types::Value(active_ctx))
        })
    });

    // --- Event: chat_history_get ---
    plugin.register_event("chat_history_get", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            require_trigger("chat_history_get", &payload)?;

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            let active_ctx = ensure_active_context(&session_name, &session_arc)?;
            let history = session_arc.get_history_for_context(&active_ctx)?;

            Ok(Types::Value(
                serde_json::to_value(history).map_err(InferenceError::from)?,
            ))
        })
    });

    // --- Event: chat_history_clear ---
    plugin.register_event("chat_history_clear", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            require_trigger("chat_history_clear", &payload)?;

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            let active_ctx = ensure_active_context(&session_name, &session_arc)?;
            session_arc.load_chat_history_in_context(&active_ctx, Vec::new())?;

            Ok(Types::Success)
        })
    });

    // --- Event: model_load ---
    plugin.register_event("model_load", |payload, ctx| {
        let backend = Arc::clone(&ctx.backend);
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value containing ModelMetadata payload",
                )
                .into());
            };

            let model_meta: ModelMetadata =
                serde_json::from_value(value).map_err(InferenceError::from)?;

            let (path_str, params, tool_settings) = match model_meta.params {
                ModelParameters::LlamaCpp {
                    path,
                    params,
                    tool_settings,
                } => (path, params, tool_settings),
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
            let session: SharedSession = Arc::new(LlamaSession::new_session(
                model_meta.model_name.clone(),
                context_name,
                model,
                params,
                sampler,
                backend,
                ctx_params,
                model_meta.system_prompt,
                tool_settings,
            ));

            let mut in_session_name = model_meta.model_name.clone();
            let mut i = 1;
            loop {
                match active_sessions.entry(in_session_name.clone()) {
                    Entry::Occupied(_) => {
                        in_session_name = format!("{}--{}", &model_meta.model_name, i);
                        i += 1;
                    }
                    Entry::Vacant(vacant) => {
                        vacant.insert(session);
                        break;
                    }
                }
            }

            current_model_name.store(Arc::new(Some(in_session_name.clone())));

            Ok(Types::Value(serde_json::Value::String(in_session_name)))
        })
    });

    // --- Event: model_unload ---
    plugin.register_event("model_unload", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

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

            let current = (**current_model_name.load()).clone();
            if current.as_deref() == Some(model_name.as_str()) {
                let next_active = active_sessions
                    .iter()
                    .next()
                    .map(|entry| entry.key().clone());
                current_model_name.store(Arc::new(next_active));
            }

            Ok(Types::Success)
        })
    });

    // --- Event: model_list ---
    plugin.register_event("model_list", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);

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
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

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

            current_model_name.store(Arc::new(Some(session_name)));
            Ok(Types::Success)
        })
    });

    // --- Event: model_active_get ---
    plugin.register_event("model_active_get", |payload, ctx| {
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            require_trigger("model_active_get", &payload)?;

            let active = (**current_model_name.load())
                .clone()
                .map_or(Value::Null, Value::String);

            Ok(Types::Value(active))
        })
    });

    // --- Event: context_create ---
    plugin.register_event("context_create", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);
        let config = ctx.config.clone();

        Box::pin(async move {
            let (_, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;

            let (system_prompt, tool_settings) =
                resolve_model_context_input("context_create", payload, &session_arc)?;

            let name = LlamaSession::generate_context_name();
            let context_manager = build_context_manager(
                Arc::clone(&session_arc),
                &name,
                config,
                system_prompt,
                tool_settings,
            )
            .await?;

            session_arc.create_context_session(name.clone(), context_manager)?;
            if session_arc
                .snapshot_current_context_name()
                .trim()
                .is_empty()
            {
                session_arc.set_current_context_name(name.clone());
            }

            Ok(Types::Value(serde_json::Value::String(name)))
        })
    });

    // --- Event: context_create_and_switch ---
    plugin.register_event("context_create_and_switch", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);
        let config = ctx.config.clone();

        Box::pin(async move {
            let (_, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;

            let (system_prompt, tool_settings) =
                resolve_model_context_input("context_create_and_switch", payload, &session_arc)?;

            let name = LlamaSession::generate_context_name();
            let context_manager = build_context_manager(
                Arc::clone(&session_arc),
                &name,
                config,
                system_prompt,
                tool_settings,
            )
            .await?;

            session_arc.create_context_session(name.clone(), context_manager)?;
            session_arc.set_current_context_name(name.clone());

            Ok(Types::Value(serde_json::Value::String(name)))
        })
    });

    // --- Event: context_switch ---
    plugin.register_event("context_switch", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            let Types::Value(Value::String(target_ctx_name)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) containing context session name",
                )
                .into());
            };

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;

            let context_exists = {
                let guard = session_arc.inner.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
                })?;
                guard.with(|fields| fields.contexts.contains_key(&target_ctx_name))
            };

            if !context_exists {
                return Err(InferenceError::ContextNotFound {
                    session: session_name,
                    context: target_ctx_name,
                }
                .into());
            }

            session_arc.set_current_context_name(target_ctx_name);
            Ok(Types::Success)
        })
    });

    // --- Event: context_delete ---
    plugin.register_event("context_delete", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            let Types::Value(Value::String(target_ctx_name)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) containing context session name",
                )
                .into());
            };

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;

            let next_fallback = {
                let mut guard = session_arc.inner.lock().map_err(|_| {
                    InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
                })?;

                let existed =
                    guard.with_mut(|fields| fields.contexts.remove(&target_ctx_name).is_some());
                if !existed {
                    return Err(InferenceError::ContextNotFound {
                        session: session_name,
                        context: target_ctx_name,
                    }
                    .into());
                }

                guard.with(|fields| fields.contexts.keys().next().cloned().unwrap_or_default())
            };

            if session_arc.snapshot_current_context_name() == target_ctx_name {
                session_arc.set_current_context_name(next_fallback);
            }

            Ok(Types::Success)
        })
    });

    // --- Event: chat_mode_set ---
    plugin.register_event("chat_mode_set", |payload, ctx| {
        let active_sessions = Arc::clone(&ctx.active_sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            let Types::Value(Value::Bool(enabled)) = payload else {
                return Err(InferenceError::custom(
                    "Invalid payload type for 'chat_mode_set'. Expected Types::Value(Bool)",
                )
                .into());
            };

            let (session_name, session_arc) =
                get_active_session_handle(&active_sessions, &current_model_name)?;
            let target_ctx = ensure_active_context(&session_name, &session_arc)?;
            session_arc.set_chat_mode(&target_ctx, enabled)?;

            Ok(Types::Success)
        })
    });
}
