use crate::auth::resolve_openai_api_key;
use crate::{OpenAiContext, OpenAiContextManager, OpenAiContextSession, OpenAiSession, config};
use chryzantema_config::ClientConfig;
use chryzantema_error::InferenceError;
use chryzantema_petal::Petal;
use chryzantema_proto::{
    ChatMetadata, ModelContext as ProtoModelContext, ModelMetadata, ModelParameters,
    OpenAiModelParameters, Prompt, ResolvedConfig, ToolSettings,
};
use chryzantema_types::Types;
use dashmap::mapref::entry::Entry;
use serde_json::Value;
use std::sync::Arc;

fn resolve_client_config(config: Option<ResolvedConfig>) -> ClientConfig {
    let from_ctx = config.and_then(|conf| {
        conf.values
            .get(config::CONTEXT_MANAGER_SETTING_KEY)
            .and_then(|v| serde_json::from_value::<ClientConfig>(v.clone()).ok())
    });

    from_ctx.unwrap_or_else(|| {
        config::config()
            .and_then(|cfg| {
                cfg.to_resolved_config()
                    .values
                    .remove(config::CONTEXT_MANAGER_SETTING_KEY)
            })
            .and_then(|v| serde_json::from_value::<ClientConfig>(v).ok())
            .unwrap_or_default()
    })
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

fn require_active_context_session(
    session_name: &str,
    session: &OpenAiSession,
) -> Result<(String, OpenAiContextSession), InferenceError> {
    let active_ctx = session.get_current_context_name();
    if active_ctx.trim().is_empty() {
        return Err(InferenceError::ContextNotFound {
            session: session_name.to_string(),
            context: active_ctx,
        });
    }

    let ctx_session = session.get_context_session(&active_ctx).ok_or_else(|| {
        InferenceError::ContextNotFound {
            session: session_name.to_string(),
            context: active_ctx.clone(),
        }
    })?;

    Ok((active_ctx, ctx_session))
}

fn resolve_model_context_input(
    event_name: &str,
    payload: Types,
    session: &OpenAiSession,
) -> Result<(String, ToolSettings), InferenceError> {
    match payload {
        Types::Value(Value::Null) => Ok((
            session.default_system_prompt.clone(),
            session.default_tool_settings.clone(),
        )),
        Types::Value(value) => {
            let ctx_meta: ProtoModelContext =
                serde_json::from_value(value).map_err(InferenceError::from)?;
            Ok((ctx_meta.system_prompt, ctx_meta.tool_settings))
        }
        _ => Err(InferenceError::custom(format!(
            "Expected Types::Value (ModelContext or Null) for '{event_name}'"
        ))),
    }
}

async fn create_initialized_context_manager(
    context_name: &str,
    config: Option<ResolvedConfig>,
    system_prompt: String,
    tool_settings: ToolSettings,
) -> Result<OpenAiContextManager, InferenceError> {
    let client_config = resolve_client_config(config);
    let mut mgr =
        OpenAiContextManager::new(context_name, client_config, system_prompt, tool_settings)
            .await?;
    mgr.init_tools().await?;
    Ok(mgr)
}

pub fn register_events(plugin: &mut Petal<OpenAiContext>) {
    // --- 1. ask ---
    plugin.register_event("ask", |payload, ctx| {
        let http_client = ctx.http_client.clone();
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(InferenceError::custom(
                    "Wrong data type for 'ask': expected Types::Value",
                )
                .into());
            };
            let prompt: Prompt = serde_json::from_value(value).map_err(InferenceError::from)?;

            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            let (_, ctx_session) = require_active_context_session(&active_model, &session)?;
            let response_text = ctx_session
                .ask(
                    &session.model_config,
                    prompt.role,
                    prompt.message,
                    prompt.reasoning_effort,
                )
                .await?;

            // Keep http_client alive for the duration of the async request.
            let _ = &http_client;

            Ok(Types::Value(Value::String(response_text)))
        })
    });

    // --- 2. chat_load ---
    plugin.register_event("chat_load", |payload, ctx| {
        let http_client = ctx.http_client.clone();
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);
        let config = ctx.clone_config();

        Box::pin(async move {
            let Types::Value(value) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value payload for 'chat_load'",
                )
                .into());
            };
            let meta: ChatMetadata = serde_json::from_value(value).map_err(InferenceError::from)?;

            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            let system_prompt = meta
                .messages
                .iter()
                .find(|m| m.role == "system")
                .map(|m| m.message.clone())
                .unwrap_or_else(|| session.default_system_prompt.clone());

            let new_ctx_name = OpenAiSession::generate_context_name();
            let mut mgr = create_initialized_context_manager(
                &new_ctx_name,
                config,
                system_prompt,
                session.default_tool_settings.clone(),
            )
            .await?;
            mgr.set_history(meta.messages);

            let current_ctx = session.get_current_context_name();
            let needs_new_context = current_ctx.trim().is_empty()
                || session.contexts.is_empty()
                || !session.contexts.contains_key(&current_ctx);

            if needs_new_context {
                let ctx_session = OpenAiContextSession::new(
                    mgr,
                    http_client,
                    true,
                    session.model_config.api_type.clone(),
                );
                session.contexts.insert(new_ctx_name.clone(), ctx_session);
                session.set_current_context_name(new_ctx_name);
            } else if let Some(existing) = session.get_context_session(&current_ctx) {
                let mut guard = existing.context_manager.write().await;
                *guard = mgr;
            }

            Ok(Types::Success)
        })
    });

    // --- 3. chat_history_get ---
    plugin.register_event("chat_history_get", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            require_trigger("chat_history_get", &payload)?;

            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            let (_, ctx_session) = require_active_context_session(&active_model, &session)?;
            let history = {
                let guard = ctx_session.context_manager.read().await;
                guard.get_history().to_vec()
            };

            Ok(Types::Value(
                serde_json::to_value(history).map_err(InferenceError::from)?,
            ))
        })
    });

    // --- 4. chat_history_clear ---
    plugin.register_event("chat_history_clear", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            require_trigger("chat_history_clear", &payload)?;

            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            let (_, ctx_session) = require_active_context_session(&active_model, &session)?;
            {
                let mut guard = ctx_session.context_manager.write().await;
                guard.clear_history();
            }

            Ok(Types::Success)
        })
    });

    // --- 5. chat_mode_set ---
    plugin.register_event("chat_mode_set", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            let Types::Value(Value::Bool(enabled)) = payload else {
                return Err(InferenceError::custom(
                    "Invalid payload type for 'chat_mode_set'. Expected Types::Value(Bool)",
                )
                .into());
            };

            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            session.set_chat_mode_all(enabled);
            Ok(Types::Success)
        })
    });

    // --- 6. model_load ---
    plugin.register_event("model_load", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);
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

            let (params, default_tool_settings): (OpenAiModelParameters, ToolSettings) =
                match model_meta.params {
                    ModelParameters::OpenAiApi {
                        params,
                        tool_settings,
                    } => (params, tool_settings),
                    _ => {
                        return Err(InferenceError::custom(
                            "openai petal only supports ModelParameters::OpenAiApi",
                        )
                        .into());
                    }
                };

            // Verify API key is available in env or OS keyring.
            let _ = resolve_openai_api_key()?;
            tracing::info!(params = ? params, "wtf2");
            let initial_ctx_name = OpenAiSession::generate_context_name();
            let session = Arc::new(OpenAiSession::new(
                initial_ctx_name,
                params,
                model_meta.system_prompt,
                default_tool_settings,
            ));

            let mut registered_name = model_meta.model_name.clone();
            let mut suffix = 1usize;
            loop {
                match sessions.entry(registered_name.clone()) {
                    Entry::Occupied(_) => {
                        registered_name = format!("{}--{}", model_meta.model_name, suffix);
                        suffix += 1;
                    }
                    Entry::Vacant(vacant) => {
                        vacant.insert(session);
                        break;
                    }
                }
            }

            current_model_name.store(Arc::new(Some(registered_name.clone())));

            Ok(Types::Value(serde_json::Value::String(registered_name)))
        })
    });

    // --- 7. model_unload ---
    plugin.register_event("model_unload", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            let Types::Value(Value::String(model_name)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) for 'model_unload'",
                )
                .into());
            };

            if sessions.remove(&model_name).is_none() {
                return Err(InferenceError::SessionNotFound(model_name).into());
            }

            let current = (**current_model_name.load()).clone();
            if current.as_deref() == Some(model_name.as_str()) {
                let next_model = sessions.iter().next().map(|entry| entry.key().clone());
                current_model_name.store(Arc::new(next_model));
            }

            Ok(Types::Success)
        })
    });

    // --- 8. model_list ---
    plugin.register_event("model_list", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);

        Box::pin(async move {
            require_trigger("model_list", &payload)?;
            let names: Vec<String> = sessions.iter().map(|entry| entry.key().clone()).collect();
            Ok(Types::Value(
                serde_json::to_value(names).map_err(InferenceError::from)?,
            ))
        })
    });

    // --- 9. model_switch ---
    plugin.register_event("model_switch", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            let Types::Value(Value::String(session_name)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) for 'model_switch'",
                )
                .into());
            };

            if !sessions.contains_key(&session_name) {
                return Err(InferenceError::SessionNotFound(session_name).into());
            }

            current_model_name.store(Arc::new(Some(session_name)));
            Ok(Types::Success)
        })
    });

    // --- 10. model_active_get ---
    plugin.register_event("model_active_get", |payload, ctx| {
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            require_trigger("model_active_get", &payload)?;
            let active: Option<String> = (**current_model_name.load()).clone();
            let payload = serde_json::to_value(active).map_err(InferenceError::from)?;
            Ok(Types::Value(payload))
        })
    });

    // --- 11. context_create ---
    plugin.register_event("context_create", |payload, ctx| {
        let http_client = ctx.http_client.clone();
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);
        let config = ctx.clone_config();

        Box::pin(async move {
            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            let (system_prompt, tool_settings) =
                resolve_model_context_input("context_create", payload, &session)?;

            let new_ctx_name = OpenAiSession::generate_context_name();
            let mgr = create_initialized_context_manager(
                &new_ctx_name,
                config,
                system_prompt,
                tool_settings,
            )
            .await?;

            let ctx_session = OpenAiContextSession::new(
                mgr,
                http_client,
                true,
                session.model_config.api_type.clone(),
            );
            session.contexts.insert(new_ctx_name.clone(), ctx_session);

            if session.get_current_context_name().trim().is_empty() {
                session.set_current_context_name(new_ctx_name.clone());
            }

            Ok(Types::Value(serde_json::Value::String(new_ctx_name)))
        })
    });

    // --- 12. context_create_and_switch ---
    plugin.register_event("context_create_and_switch", |payload, ctx| {
        let http_client = ctx.http_client.clone();
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);
        let config = ctx.clone_config();

        Box::pin(async move {
            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            let (system_prompt, tool_settings) =
                resolve_model_context_input("context_create_and_switch", payload, &session)?;

            let new_ctx_name = OpenAiSession::generate_context_name();
            let mgr = create_initialized_context_manager(
                &new_ctx_name,
                config,
                system_prompt,
                tool_settings,
            )
            .await?;

            let ctx_session = OpenAiContextSession::new(
                mgr,
                http_client,
                true,
                session.model_config.api_type.clone(),
            );
            session.contexts.insert(new_ctx_name.clone(), ctx_session);
            session.set_current_context_name(new_ctx_name.clone());

            Ok(Types::Value(serde_json::Value::String(new_ctx_name)))
        })
    });

    // --- 13. context_switch ---
    plugin.register_event("context_switch", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            let Types::Value(Value::String(target_ctx)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) for 'context_switch'",
                )
                .into());
            };

            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            if !session.contexts.contains_key(&target_ctx) {
                return Err(InferenceError::ContextNotFound {
                    session: active_model,
                    context: target_ctx,
                }
                .into());
            }

            session.set_current_context_name(target_ctx);
            Ok(Types::Success)
        })
    });

    // --- 14. context_delete ---
    plugin.register_event("context_delete", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            let Types::Value(Value::String(target_ctx)) = payload else {
                return Err(InferenceError::custom(
                    "Expected Types::Value(String) for 'context_delete'",
                )
                .into());
            };

            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            if session.contexts.remove(&target_ctx).is_none() {
                return Err(InferenceError::ContextNotFound {
                    session: active_model,
                    context: target_ctx,
                }
                .into());
            }

            if session.get_current_context_name() == target_ctx {
                let fallback = session
                    .contexts
                    .iter()
                    .next()
                    .map(|entry| entry.key().clone())
                    .unwrap_or_default();
                session.set_current_context_name(fallback);
            }

            Ok(Types::Success)
        })
    });

    // --- 15. context_list ---
    plugin.register_event("context_list", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            require_trigger("context_list", &payload)?;

            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            let names: Vec<String> = session
                .contexts
                .iter()
                .map(|entry| entry.key().clone())
                .collect();

            Ok(Types::Value(
                serde_json::to_value(names).map_err(InferenceError::from)?,
            ))
        })
    });

    // --- 16. context_active_get ---
    plugin.register_event("context_active_get", |payload, ctx| {
        let sessions = Arc::clone(&ctx.sessions);
        let current_model_name = Arc::clone(&ctx.current_model_name);

        Box::pin(async move {
            require_trigger("context_active_get", &payload)?;

            let active_model = (**current_model_name.load())
                .clone()
                .ok_or(InferenceError::NoActiveModel)?;
            let session = sessions
                .get(&active_model)
                .map(|e| Arc::clone(e.value()))
                .ok_or_else(|| InferenceError::SessionNotFound(active_model.clone()))?;

            let active_ctx = session.get_current_context_name();
            let value = if active_ctx.trim().is_empty() {
                Value::Null
            } else {
                Value::String(active_ctx)
            };

            Ok(Types::Value(value))
        })
    });
}
