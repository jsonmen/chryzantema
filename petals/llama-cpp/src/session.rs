#![allow(clippy::too_many_arguments)]

use crate::ContextManager;
use arc_swap::ArcSwap;
use async_trait::async_trait;
use chryzantema_error::{ChryzantemaError, InferenceError};
use chryzantema_petal::PetalContext;
use chryzantema_proto::{ChatMessage, LlamaParameters, ResolvedConfig, ToolSettings};
use dashmap::DashMap;
use llama_cpp_2::{
    context::{LlamaContext, params::LlamaContextParams},
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::LlamaModel,
    sampling::LlamaSampler,
};
use ouroboros::self_referencing;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct LlamaContextSend<'a>(pub LlamaContext<'a>);
pub struct LlamaSamplerSend(pub LlamaSampler);

// SAFE: We are only transferring ownership of the sampler and context between threads.
// Because it sits inside a Mutex, it is never accessed concurrently.
unsafe impl<'a> Send for LlamaContextSend<'a> {}
unsafe impl Send for LlamaSamplerSend {}

pub struct LlamaContextSession<'a> {
    pub context_manager: ContextManager<'static>,
    pub active_context: LlamaContextSend<'a>,
    pub chat_mode: bool,
    pub n_past: i32,
}

#[self_referencing(pub_extras)]
pub struct LlamaSessionInner {
    pub model_name: String,
    pub active_model: LlamaModel,
    pub params: LlamaParameters,
    pub context_params: LlamaContextParams,
    pub active_sampler: LlamaSamplerSend,
    pub backend: Arc<LlamaBackend>,
    pub default_system_prompt: String,
    pub default_tool_settings: ToolSettings,

    #[borrows(active_model)]
    #[not_covariant]
    pub contexts: HashMap<String, LlamaContextSession<'this>>,
}

// SAFE: All borrowed fields in `contexts` borrow from `active_model` within the same
// `LlamaSessionInner`, and access is serialized by `Mutex`.
unsafe impl Send for LlamaSessionInner {}
unsafe impl Sync for LlamaSessionInner {}

pub struct LlamaSession {
    pub model_name: String,
    pub params: LlamaParameters,
    pub default_system_prompt: String,
    pub default_tool_settings: ToolSettings,
    pub current_context_name: Arc<ArcSwap<String>>,
    pub inner: Mutex<LlamaSessionInner>,
}

impl LlamaSession {
    pub fn new_session(
        model_name: String,
        context_name: String,
        active_model: LlamaModel,
        params: LlamaParameters,
        active_sampler: LlamaSampler,
        backend: Arc<LlamaBackend>,
        context_params: LlamaContextParams,
        default_system_prompt: impl Into<String>,
        default_tool_settings: ToolSettings,
    ) -> Self {
        let default_system_prompt = default_system_prompt.into();
        let inner = LlamaSessionInnerBuilder {
            model_name: model_name.clone(),
            active_model,
            params: params.clone(),
            context_params,
            active_sampler: LlamaSamplerSend(active_sampler),
            backend: Arc::clone(&backend),
            default_system_prompt: default_system_prompt.clone(),
            default_tool_settings: default_tool_settings.clone(),
            contexts_builder: move |_model_ref| HashMap::new(),
        }
        .build();

        Self {
            model_name,
            params,
            default_system_prompt,
            default_tool_settings,
            current_context_name: Arc::new(ArcSwap::from_pointee(context_name)),
            inner: Mutex::new(inner),
        }
    }

    pub fn generate_context_name() -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        format!("{:016x}", nanos as u64)
    }

    /// Snapshots the active context name at call start so concurrent switches
    /// do not alter which context this thread/task is working on.
    pub fn snapshot_current_context_name(&self) -> String {
        (**self.current_context_name.load()).clone()
    }

    pub fn set_current_context_name(&self, name: impl Into<String>) {
        self.current_context_name.store(Arc::new(name.into()));
    }

    pub fn create_context_session(
        &self,
        context_name: String,
        context_manager: ContextManager<'static>,
    ) -> Result<(), InferenceError> {
        let mut guard = self.inner.lock().map_err(|_| {
            InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
        })?;

        guard.with_mut(|fields| {
            let new_context = fields
                .active_model
                .new_context(fields.backend, fields.context_params.clone())
                .map_err(|e| {
                    InferenceError::Decoding(format!("Unable to create llama_context: {e}"))
                })?;

            let context_session = LlamaContextSession {
                context_manager,
                active_context: LlamaContextSend(new_context),
                chat_mode: false,
                n_past: 0,
            };

            fields.contexts.insert(context_name, context_session);
            Ok(())
        })
    }

    /// Runs generation against `target_context_name` (captured before switching/generation).
    pub fn ask_in_context(
        &self,
        target_context_name: &str,
        role: String,
        message: String,
    ) -> Result<String, InferenceError> {
        let mut guard = self.inner.lock().map_err(|_| {
            InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
        })?;

        guard.with_mut(|fields| {
            let model_name = fields.model_name;
            let model = fields.active_model;
            let sampler = &mut fields.active_sampler.0;
            let params = fields.params;
            let vocab = model.vocab();

            let ctx_session = fields
                .contexts
                .get_mut(target_context_name)
                .ok_or_else(|| {
                    InferenceError::context_not_found(model_name, target_context_name)
                })?;
            let ctx = &mut ctx_session.active_context.0;
            let n_past = &mut ctx_session.n_past;
            let context_manager = &mut ctx_session.context_manager;
            let chat_mode = ctx_session.chat_mode;

            if !chat_mode {
                context_manager.clear_history();
                *n_past = 0;
                ctx.clear_kv_cache();
            }

            let prompt = context_manager.add_chat_message(role, message)?;
            let tokens = vocab.tokenize(prompt.as_bytes(), false, true);

            if tokens.is_empty() {
                return Ok(String::new());
            }

            let mut batch = LlamaBatch::new(params.batch_size as usize, 1);
            let last_index = (tokens.len() - 1) as i32;

            for (i, token) in tokens.into_iter().enumerate() {
                let i_i32 = i as i32;
                batch
                    .add(token, *n_past + i_i32, &[0], i_i32 == last_index)
                    .map_err(|e| InferenceError::BatchAddition(e.to_string()))?;
            }

            ctx.decode(&mut batch)
                .map_err(|e| InferenceError::Decoding(e.to_string()))?;
            *n_past += batch.n_tokens();

            let mut decoder = encoding_rs::UTF_8.new_decoder();
            let mut response_text = String::new();
            let n_ctx = ctx.n_ctx() as i32;
            let eos_token = vocab.eos();
            let mut last_tool_call_end = 0;

            while *n_past < n_ctx {
                let next_token = sampler.sample(ctx, batch.n_tokens() - 1);
                sampler.accept(next_token);

                if vocab.is_eog(next_token) || next_token == eos_token {
                    if let Some((tool_call_end, tool_response)) =
                        context_manager.call_tool(&response_text[last_tool_call_end..])?
                    {
                        let tool_response_prompt = context_manager
                            .add_chat_message(String::from("tool"), tool_response)?;

                        let tokens = vocab.tokenize(tool_response_prompt.as_bytes(), true, true);

                        if !tokens.is_empty() {
                            batch.clear();
                            batch
                                .add(next_token, *n_past, &[0], false)
                                .map_err(|e| InferenceError::BatchAddition(e.to_string()))?;

                            let last_index = (tokens.len() - 1) as i32;
                            for (i, token) in tokens.into_iter().enumerate() {
                                let i_i32 = i as i32;
                                batch
                                    .add(token, *n_past + 1 + i_i32, &[0], i_i32 == last_index)
                                    .map_err(|e| InferenceError::BatchAddition(e.to_string()))?;
                            }

                            ctx.decode(&mut batch)
                                .map_err(|e| InferenceError::Decoding(e.to_string()))?;
                            *n_past += batch.n_tokens();
                        }

                        last_tool_call_end += tool_call_end;
                        continue;
                    }
                    let mut tail = String::with_capacity(4);
                    let _ = decoder.decode_to_string(&[], &mut tail, true);
                    response_text.push_str(&tail);
                    break;
                }

                let output_bytes = vocab.token_to_piece(next_token, true, None);
                let max_len = decoder
                    .max_utf8_buffer_length(output_bytes.len())
                    .unwrap_or(output_bytes.len() * 3);
                let mut output_piece = String::with_capacity(max_len);

                let (_result, _read, _had_errors) =
                    decoder.decode_to_string(&output_bytes, &mut output_piece, false);

                response_text.push_str(&output_piece);

                batch.clear();
                batch
                    .add(next_token, *n_past, &[0], true)
                    .map_err(|e| InferenceError::BatchAddition(e.to_string()))?;
                ctx.decode(&mut batch)
                    .map_err(|e| InferenceError::Decoding(e.to_string()))?;
                *n_past += 1;
            }

            context_manager.add_chat_message(String::from("assistant"), response_text.clone())?;

            Ok(response_text)
        })
    }

    pub fn load_chat_history_in_context(
        &self,
        target_context_name: &str,
        messages: Vec<ChatMessage>,
    ) -> Result<(), InferenceError> {
        let mut guard = self.inner.lock().map_err(|_| {
            InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
        })?;

        guard.with_mut(|fields| {
            let session_name = fields.model_name;
            let model = fields.active_model;
            let params = fields.params;

            let ctx_session = fields
                .contexts
                .get_mut(target_context_name)
                .ok_or_else(|| {
                    InferenceError::context_not_found(session_name, target_context_name)
                })?;

            let ctx = &mut ctx_session.active_context.0;
            let n_past = &mut ctx_session.n_past;
            let context_manager = &mut ctx_session.context_manager;

            context_manager.clear_history();
            *n_past = 0;
            ctx.clear_kv_cache();
            context_manager.extend_history(messages);

            let full_prompt = context_manager.render_history(false)?;
            let vocab = model.vocab();
            let tokens = vocab.tokenize(full_prompt.as_bytes(), true, true);

            if tokens.is_empty() {
                ctx_session.chat_mode = true;
                return Ok(());
            }

            let batch_size = params.batch_size as usize;
            let mut batch = LlamaBatch::new(batch_size, 1);
            let last_token_idx = tokens.len() - 1;

            for (i, &token) in tokens.iter().enumerate() {
                batch
                    .add(token, *n_past + i as i32, &[0], i == last_token_idx)
                    .map_err(|e| InferenceError::BatchAddition(e.to_string()))?;

                if batch.n_tokens() as usize == batch_size || i == last_token_idx {
                    ctx.decode(&mut batch).map_err(|e| {
                        InferenceError::Decoding(format!(
                            "Failed to decode history batch into KV cache, n_ctx: {}: {}",
                            ctx.n_ctx(),
                            e
                        ))
                    })?;
                    *n_past += batch.n_tokens();
                    batch.clear();
                }
            }

            ctx_session.chat_mode = true;
            Ok(())
        })
    }

    pub fn set_chat_mode(
        &self,
        target_context_name: &str,
        enable: bool,
    ) -> Result<bool, InferenceError> {
        let mut guard = self.inner.lock().map_err(|_| {
            InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
        })?;

        Ok(guard.with_mut(|fields| {
            if let Some(ctx_session) = fields.contexts.get_mut(target_context_name) {
                ctx_session.chat_mode = enable;
                ctx_session.chat_mode
            } else {
                false
            }
        }))
    }

    pub fn list_context_sessions(&self) -> Result<Vec<(String, String)>, InferenceError> {
        let guard = self.inner.lock().map_err(|_| {
            InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
        })?;

        Ok(guard.with(|fields| {
            fields
                .contexts
                .iter()
                .map(|(name, ctx_session)| {
                    let last_user_msg = ctx_session
                        .context_manager
                        .get_history()
                        .iter()
                        .rev()
                        .find(|m| m.role == "user")
                        .map(|m| m.message.clone())
                        .unwrap_or_default();
                    (name.clone(), last_user_msg)
                })
                .collect()
        }))
    }

    pub fn get_history_for_context(
        &self,
        target_context_name: &str,
    ) -> Result<Vec<ChatMessage>, InferenceError> {
        let guard = self.inner.lock().map_err(|_| {
            InferenceError::MutexPoisoned("LlamaSessionInner mutex poisoned".into())
        })?;

        guard.with(|fields| {
            let ctx_session = fields.contexts.get(target_context_name).ok_or_else(|| {
                InferenceError::context_not_found(fields.model_name, target_context_name)
            })?;
            Ok(ctx_session.context_manager.get_history().to_vec())
        })
    }
}

pub type SharedSession = Arc<LlamaSession>;

pub struct LlamaCppContext {
    pub backend: Arc<LlamaBackend>,
    pub config: Option<ResolvedConfig>,
    pub active_sessions: Arc<DashMap<String, SharedSession>>,
    pub current_model_name: Arc<ArcSwap<Option<String>>>,
}

impl LlamaCppContext {
    pub fn snapshot_current_model_name(&self) -> Option<String> {
        (**self.current_model_name.load()).clone()
    }

    pub fn set_current_model_name(&self, name: Option<String>) {
        self.current_model_name.store(Arc::new(name));
    }

    pub fn load_session(&self, session_name: String) -> Result<(), InferenceError> {
        if !self.active_sessions.contains_key(&session_name) {
            return Err(InferenceError::SessionNotFound(session_name));
        }

        if self.snapshot_current_model_name().is_some() {
            self.set_current_model_name(Some(session_name));
            Ok(())
        } else {
            Err(InferenceError::NoActiveModel)
        }
    }
}

#[async_trait]
impl PetalContext for LlamaCppContext {
    async fn apply_config(
        &mut self,
        config: Option<ResolvedConfig>,
    ) -> Result<(), ChryzantemaError> {
        self.config = config;
        Ok(())
    }
}
