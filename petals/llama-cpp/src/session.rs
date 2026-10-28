#![allow(clippy::too_many_arguments)]
use crate::tool_caller::ToolCaller;
use crate::types::LlamaParameters;
use anyhow::Context;
use llama_cpp_2::{
    LogOptions,
    context::{LlamaContext, params::LlamaContextParams},
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{AddBos, LlamaChatMessage, LlamaChatTemplate, LlamaModel},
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
    pub system_prompt: String,
    pub params: LlamaParameters,
    pub active_sampler: LlamaSamplerSend,
    pub template: LlamaChatTemplate,
    pub history: Vec<LlamaChatMessage>,
    pub tool_caller: ToolCaller,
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
        system_prompt: String,
        params: LlamaParameters,
        active_sampler: LlamaSamplerSend,
        template: LlamaChatTemplate,
        backend: Arc<LlamaBackend>,
        ctx_params: LlamaContextParams,
        tool_caller: ToolCaller,
    ) -> Self {
        send_logs_to_tracing(LogOptions::default().with_logs_enabled(false));
        LlamaSessionBuilder {
            model_name,
            active_model,
            system_prompt,
            params,
            active_sampler,
            template,
            history: Vec::new(),
            chat_mode: false,
            n_past: 0,
            tool_caller,
            active_context_builder: move |model_ref| {
                let ctx = model_ref
                    .new_context(&backend, ctx_params)
                    .expect("unable to create llama_context");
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
            let history = fields.history;
            let template = fields.template;
            let system_prompt = fields.system_prompt;
            let tool_caller = &mut fields.tool_caller;
            let chat_mode = *fields.chat_mode;

            if !chat_mode {
                history.clear();
                *n_past = 0;
                ctx.clear_kv_cache();
            }

            if history.is_empty() && !system_prompt.is_empty() {
                history.push(LlamaChatMessage::new(
                    "system".to_string(),
                    system_prompt.clone(),
                )?);
            }

            history.push(LlamaChatMessage::new(role, message)?);

            let prompt = model.apply_chat_template(template, history, true)?;

            let tokens = model
                .str_to_token(&prompt, AddBos::Always)
                .with_context(|| "failed to tokenize prompt")?;

            let new_tokens = if (*n_past as usize) < tokens.len() {
                &tokens[*n_past as usize..]
            } else {
                &tokens[..]
            };

            if new_tokens.is_empty() {
                return Ok(String::new());
            }

            let mut batch = LlamaBatch::new(new_tokens.len(), 1);
            let last_index = new_tokens.len() - 1;

            for (i, &token) in new_tokens.iter().enumerate() {
                sampler.accept(token);
                batch.add(token, *n_past + i as i32, &[0], i == last_index)?;
            }

            ctx.decode(&mut batch)
                .with_context(|| format!("initial decode failed, n_ctx: {}", ctx.n_ctx()))?;
            *n_past += batch.n_tokens();

            let mut decoder = encoding_rs::UTF_8.new_decoder();
            let mut response_text = String::new();
            let n_ctx = ctx.n_ctx();
            let eos_token = model.token_eos();
            let mut last_tool_call_position = 0;
            while (*n_past).try_into().unwrap_or(0) < n_ctx {
                let next_token = sampler.sample(ctx, batch.n_tokens() - 1);
                sampler.accept(next_token);

                if model.is_eog_token(next_token) || next_token == eos_token {
                    if let Some((tool_call, tool_call_position)) =
                        LlamaSession::extract_tool_call(&response_text[last_tool_call_position..])
                    {
                        let tool_response_types = tool_caller.call_tool(&tool_call)?;
                        let tool_response = match tool_response_types {
                            chryzantema_types::Types::Message(msg) => msg,
                            chryzantema_types::Types::ErrorMessage(err) => {
                                format!("Error: {}", err)
                            }
                            chryzantema_types::Types::Custom(val) => val.to_string(),
                            _ => "Tool executed successfully.".to_string(),
                        };
                        history.push(LlamaChatMessage::new(
                            "tool".to_string(),
                            tool_response.to_string(),
                        )?);

                        // 2. Apply template and tokenize
                        let prompt = model.apply_chat_template(template, history, true)?;
                        let tokens = model
                            .str_to_token(&prompt, AddBos::Always)
                            .with_context(|| "failed to tokenize prompt")?;
                        let new_tokens = if (*n_past as usize) < tokens.len() {
                            &tokens[*n_past as usize..]
                        } else {
                            &tokens[..]
                        };

                        if new_tokens.is_empty() {
                            return Ok(String::new());
                        }

                        batch.clear();
                        batch.add(next_token, *n_past, &[0], true)?;
                        let last_index = new_tokens.len() - 1;
                        for (i, &token) in new_tokens.iter().enumerate() {
                            sampler.accept(token);
                            batch.add(token, *n_past + 1 + i as i32, &[0], i == last_index)?;
                        }
                        ctx.decode(&mut batch)
                            .with_context(|| format!("decode failed, n_ctx: {}", ctx.n_ctx()))?;
                        *n_past += batch.n_tokens();

                        last_tool_call_position += tool_call_position;
                        continue;
                    }
                    break;
                }
                let output_piece = model.token_to_piece(next_token, &mut decoder, true, None)?;
                response_text.push_str(&output_piece);
                batch.clear();
                batch.add(next_token, *n_past, &[0], true)?;
                ctx.decode(&mut batch)
                    .with_context(|| "failed to eval next token")?;
                *n_past += 1;
            }

            history.push(LlamaChatMessage::new(
                "assistant".to_string(),
                response_text.clone(),
            )?);

            Ok(response_text)
        })
    }

    /// Loads history from ChatMeta struct, populates the KV cache, and enables chat mode
    pub fn load_chat_history(&mut self, messages: Vec<(String, String)>) -> anyhow::Result<()> {
        self.with_mut(|fields| -> anyhow::Result<()> {
            let model = fields.active_model;
            let sampler = &mut fields.active_sampler.0;
            let ctx = &mut fields.active_context.0;
            let n_past = fields.n_past;
            let history = fields.history;
            let template = fields.template;
            let params = fields.params;

            // 1. Clear state and KV cache
            history.clear();
            *n_past = 0;
            ctx.clear_kv_cache();

            // 2. Re-populate history struct
            if !fields.system_prompt.is_empty() {
                history.push(LlamaChatMessage::new(
                    "system".to_string(),
                    fields.system_prompt.clone(),
                )?);
            }

            for (role, msg) in messages {
                history.push(LlamaChatMessage::new(role, msg)?);
            }

            if history.is_empty() {
                *fields.chat_mode = true;
                return Ok(());
            }

            let full_prompt = model.apply_chat_template(template, history, false)?;

            let tokens = model
                .str_to_token(&full_prompt, AddBos::Always)
                .with_context(|| "failed to tokenize loaded chat history")?;

            if tokens.is_empty() {
                *fields.chat_mode = true;
                return Ok(());
            }

            // 4. Decode tokens into KV cache
            let batch_size = params.batch_size as usize;
            let mut batch = LlamaBatch::new(batch_size, 1);
            let last_token_idx = tokens.len() - 1;

            for (i, &token) in tokens.iter().enumerate() {
                sampler.accept(token);
                batch.add(token, *n_past + i as i32, &[0], i == last_token_idx)?;

                if batch.n_tokens() as usize == batch_size || i == last_token_idx {
                    ctx.decode(&mut batch).with_context(|| {
                        format!(
                            "failed to decode history batch into KV cache, n_ctx: {}",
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

    /// Extracts the raw <tool_call>...</tool_call> block from the model's output.
    pub fn extract_tool_call(response: &str) -> Option<(String, usize)> {
        let start = response.find("<tool_call>")?;
        let end = response.find("</tool_call>")? + 11;
        Some((response[start..end].to_string(), end))
    }

    /// Appends the tool's result to the chat history and generates the final reasoned response.
    pub fn append_tool_result_and_generate(&mut self, tool_result: &str) -> anyhow::Result<String> {
        self.with_mut(|fields| -> anyhow::Result<String> {
            let model = fields.active_model;
            let sampler = &mut fields.active_sampler.0;
            let ctx = &mut fields.active_context.0;
            let n_past = fields.n_past;
            let history = fields.history;
            let template = fields.template;
            let params = fields.params;

            // 1. Add tool result to history
            history.push(LlamaChatMessage::new(
                "tool".to_string(),
                tool_result.to_string(),
            )?);

            // 2. Apply template and tokenize
            let prompt = model.apply_chat_template(template, history, true)?;
            let tokens = model
                .str_to_token(&prompt, AddBos::Always)
                .with_context(|| "failed to tokenize prompt")?;

            let new_tokens = if (*n_past as usize) < tokens.len() {
                &tokens[*n_past as usize..]
            } else {
                &tokens[..]
            };

            if new_tokens.is_empty() {
                return Ok(String::new());
            }

            // 3. Decode into KV cache
            let mut batch = LlamaBatch::new(new_tokens.len(), 1);
            let last_index = new_tokens.len() - 1;
            for (i, &token) in new_tokens.iter().enumerate() {
                sampler.accept(token);
                batch.add(token, *n_past + i as i32, &[0], i == last_index)?;
            }
            ctx.decode(&mut batch)
                .with_context(|| format!("decode failed, n_ctx: {}", ctx.n_ctx()))?;
            *n_past += batch.n_tokens();

            // 4. Generate response
            let mut decoder = encoding_rs::UTF_8.new_decoder();
            let mut response_text = String::new();
            let n_ctx = ctx.n_ctx();
            let eos_token = model.token_eos();

            while (*n_past).try_into().unwrap_or(0) < n_ctx {
                let next_token = sampler.sample(ctx, batch.n_tokens() - 1);
                sampler.accept(next_token);

                if model.is_eog_token(next_token) || next_token == eos_token {
                    break;
                }
                let output_piece = model.token_to_piece(next_token, &mut decoder, true, None)?;
                response_text.push_str(&output_piece);
                batch.clear();
                batch.add(next_token, *n_past, &[0], true)?;
                ctx.decode(&mut batch)
                    .with_context(|| "failed to eval next token")?;
                *n_past += 1;
            }

            history.push(LlamaChatMessage::new(
                "assistant".to_string(),
                response_text.clone(),
            )?);
            Ok(response_text)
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
        // 1. Lock active_sessions to verify the session exists in the HashMap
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

        // 2. Lock current_model_name and update it if initialized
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
