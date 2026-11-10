#![allow(clippy::too_many_arguments)]

use crate::ContextManager;
use anyhow::Context;
use async_trait::async_trait;
use chryzantema_petal::PetalContext;
use chryzantema_proto::{ChatMessage, LlamaParameters, ResolvedConfig};
use llama_cpp_2::{
    LogOptions,
    context::{LlamaContext, params::LlamaContextParams},
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{AddBos, LlamaModel},
    sampling::LlamaSampler,
    send_logs_to_tracing,
};
use ouroboros::self_referencing;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub struct LlamaContextSend<'a>(pub LlamaContext<'a>);
pub struct LlamaSamplerSend(pub LlamaSampler);

unsafe impl<'a> Send for LlamaContextSend<'a> {}
unsafe impl<'a> Sync for LlamaContextSend<'a> {}
unsafe impl Send for LlamaSamplerSend {}
unsafe impl Sync for LlamaSamplerSend {}

#[self_referencing]
pub struct LlamaSession {
    pub model_name: String,
    pub active_model: LlamaModel,
    pub params: LlamaParameters,
    pub active_sampler: LlamaSamplerSend,
    pub context_manager: ContextManager<'static>,
    pub chat_mode: bool,
    pub n_past: i32,

    #[borrows(active_model)]
    #[not_covariant]
    pub active_context: LlamaContextSend<'this>,
}

impl LlamaSession {
    /// Creates a new self-referencing session safely within the module scope
    pub fn new_session(
        model_name: String,
        active_model: LlamaModel,
        params: LlamaParameters,
        active_sampler: LlamaSamplerSend,
        backend: Arc<LlamaBackend>,
        ctx_params: LlamaContextParams,
        context_manager: ContextManager<'static>,
    ) -> Self {
        send_logs_to_tracing(LogOptions::default().with_logs_enabled(false));

        LlamaSessionBuilder {
            model_name,
            active_model,
            params,
            active_sampler,
            context_manager,
            chat_mode: false,
            n_past: 0,
            active_context_builder: move |model_ref| {
                let ctx = model_ref
                    .new_context(&backend, ctx_params)
                    .expect("Unable to create llama_context");
                LlamaContextSend(ctx)
            },
        }
        .build()
    }

    /// Handles prompt tokenization, context decoding, and response sampling
    pub fn ask(&mut self, role: String, message: String) -> anyhow::Result<String> {
        self.with_mut(|mut fields| -> anyhow::Result<String> {
            let model = fields.active_model;
            let sampler = &mut fields.active_sampler.0;
            let ctx = &mut fields.active_context.0;
            let n_past = fields.n_past;
            let params = fields.params;
            let context_manager = &mut fields.context_manager;
            let chat_mode = *fields.chat_mode;

            if !chat_mode {
                context_manager.clear_history();
                *n_past = 0;
                ctx.clear_kv_cache();
            }

            let prompt = context_manager.add_chat_message(role, message)?;

            let tokens = model
                .str_to_token(&prompt, AddBos::Never)
                .context("Prompt Tokenization Error")?;

            if tokens.is_empty() {
                return Ok(String::new());
            }

            let mut batch = LlamaBatch::new(params.batch_size as usize, 1);
            let last_index = (tokens.len() - 1) as i32;

            for (i, token) in (0_i32..).zip(tokens) {
                batch
                    .add(token, *n_past + i, &[0], i == last_index)
                    .context("Failed to add token to batch")?;
            }

            ctx.decode(&mut batch).context("Decoding Error")?;
            *n_past += batch.n_tokens();

            let mut decoder = encoding_rs::UTF_8.new_decoder();
            let mut response_text = String::new();
            let n_ctx = ctx.n_ctx();
            let eos_token = model.token_eos();
            let mut last_tool_call_end = 0;

            while *n_past < n_ctx as i32 {
                let next_token = sampler.sample(ctx, batch.n_tokens() - 1);
                sampler.accept(next_token);

                if model.is_eog_token(next_token) || next_token == eos_token {
                    if let Some((tool_call_end, tool_response)) =
                        context_manager.call_tool(&response_text[last_tool_call_end..])?
                    {
                        let tool_response_prompt = context_manager
                            .add_chat_message(String::from("tool"), tool_response)?;

                        let tokens = model
                            .str_to_token(&tool_response_prompt, AddBos::Never)
                            .context("Prompt Tokenization Error")?;

                        if !tokens.is_empty() {
                            batch.clear();
                            batch
                                .add(next_token, *n_past, &[0], true)
                                .context("Failed to add token to batch")?;

                            let last_index = (tokens.len() - 1) as i32;
                            for (i, token) in (0_i32..).zip(tokens) {
                                batch
                                    .add(token, *n_past + 1 + i, &[0], i == last_index)
                                    .context("Failed to add token to batch")?;
                            }

                            ctx.decode(&mut batch).context("Decoding Error")?;
                            *n_past += batch.n_tokens();
                        }

                        last_tool_call_end += tool_call_end;
                        continue;
                    }
                    break;
                }

                let output_piece = model.token_to_piece(next_token, &mut decoder, true, None)?;
                response_text.push_str(&output_piece);

                batch.clear();
                batch
                    .add(next_token, *n_past, &[0], true)
                    .context("Failed to add token to batch")?;
                ctx.decode(&mut batch).context("Decoding Error")?;
                *n_past += 1;
            }
            let _ = context_manager
                .add_chat_message(String::from("assistant"), response_text.clone())?;

            Ok(response_text)
        })
    }

    /// Loads history from ChatMeta struct, populates the KV cache, and enables chat mode
    pub fn load_chat_history(&mut self, messages: Vec<ChatMessage>) -> anyhow::Result<()> {
        self.with_mut(|mut fields| -> anyhow::Result<()> {
            let model = fields.active_model;
            let ctx = &mut fields.active_context.0;
            let n_past = fields.n_past;
            let params = fields.params;
            let context_manager = &mut fields.context_manager;

            context_manager.clear_history();
            *n_past = 0;
            ctx.clear_kv_cache();
            context_manager.extend_history(messages);

            let full_prompt = context_manager.render_history(false)?;
            let tokens = model
                .str_to_token(&full_prompt, AddBos::Always)
                .context("Failed to tokenize loaded chat history")?;

            if tokens.is_empty() {
                *fields.chat_mode = true;
                return Ok(());
            }

            let batch_size = params.batch_size as usize;
            let mut batch = LlamaBatch::new(batch_size, 1);
            let last_token_idx = tokens.len() - 1;

            for (i, &token) in tokens.iter().enumerate() {
                batch
                    .add(token, *n_past + i as i32, &[0], i == last_token_idx)
                    .context("Failed to add token to batch")?;

                if batch.n_tokens() as usize == batch_size || i == last_token_idx {
                    ctx.decode(&mut batch).with_context(|| {
                        format!(
                            "Failed to decode history batch into KV cache, n_ctx: {}",
                            ctx.n_ctx()
                        )
                    })?;
                    *n_past += batch.n_tokens();
                    batch.clear();
                }
            }

            *fields.chat_mode = true;
            Ok(())
        })
    }

    pub fn set_chat_mode(&mut self, enable: bool) -> bool {
        self.with_chat_mode_mut(|c| {
            *c = enable;
            *c
        })
    }
}

pub struct LlamaCppContext {
    pub backend: Arc<LlamaBackend>,
    pub active_sessions: Arc<Mutex<HashMap<String, LlamaSession>>>,
    pub current_model_name: Arc<Mutex<Option<String>>>,
}

impl LlamaCppContext {
    pub fn load_session(&self, session_name: String) -> anyhow::Result<()> {
        let sessions = self
            .active_sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

        if !sessions.contains_key(&session_name) {
            anyhow::bail!(
                "Session '{}' does not exist in active sessions",
                session_name
            );
        }

        let mut model_name = self
            .current_model_name
            .lock()
            .map_err(|_| anyhow::anyhow!("Mutex poisoned"))?;

        if model_name.is_some() {
            *model_name = Some(session_name);
            Ok(())
        } else {
            anyhow::bail!("No session created")
        }
    }
}
#[async_trait]
impl PetalContext for LlamaCppContext {
    async fn apply_config(&mut self, _config: Option<ResolvedConfig>) -> anyhow::Result<()> {
        Ok(())
    }
}
