use async_trait::async_trait;
use anyhow::{bail, Context};
use chryzantema_sdk::{LlmEvent, EventKind, Petal, PetalCli, Types, PetalKind};
use hf_hub::api::tokio::Api;
use std::path::PathBuf;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tokio::runtime::Handle;
use llama_cpp_2::llama_batch::LlamaBatch;
use std::fs;
use clap::{FromArgMatches, Args, Command};
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::model::{LlamaModel, params::{LlamaModelParams, LlamaSplitMode}, AddBos, LlamaChatTemplate, LlamaChatMessage};
use llama_cpp_2::context::{LlamaContext, params::LlamaContextParams};
use llama_cpp_2::sampling::LlamaSampler;
use core::num::NonZeroU32;
use ouroboros::self_referencing;

#[derive(Args, Serialize, Deserialize, Debug, Clone)]
pub struct ModelMeta {
    #[arg(skip)]    
    #[serde(default)]
    path: PathBuf,
    #[arg(long)]
    context_size: Option<u32>,
    #[arg(long, default_value_t = String::from("You are helpful assistant"))]
    system_prompt: String,
    #[arg(long)]
    flash_attn: Option<i32>,
    #[arg(long, default_value_t = 0)]
    main_gpu_index: i32,
    #[arg(long)]
    number_of_cpu_threads: Option<usize>,
    #[arg(long, default_value_t = 2048)]
    batch_size: u32,
    #[arg(long, default_value_t = 512)]
    physical_batch_size: u32,
    #[arg(long, default_value_t = false)]
    mlock: bool,
    #[arg(long, default_value_t = 0.8)]
    temp: f32,
    #[arg(long, default_value_t = 0.1)]
    min_p: f32,
    #[arg(long, default_value_t = 0.95)]
    top_p: f32,
    #[arg(long, default_value_t = 40)]
    top_k: usize,
    #[arg(long, default_value_t = -1)]
    max_predict: i32,
    #[arg(long)]
    stop_strings: Option<Vec<String>>,
    #[arg(long, default_value_t = -1)]
    seed: i32,
    #[arg(long, default_value_t = 1.0)]
    repeat_penalty: f32,
    #[arg(long, default_value_t = 64)]
    repeat_last_n: usize,
    #[arg(long, default_value_t = 0.0)]
    presence_penalty: f32,
    #[arg(long, default_value_t = 0.0)]
    frequency_penalty: f32,
    #[arg(long, default_value_t = 0.0)]
    dry_multiplier: f32,
    #[arg(long, default_value_t = 0)]
    micro_stat: usize,
    #[arg(long, default_value_t = -1)]
    n_gpu_layers: i32,
    #[arg(long, default_value_t = String::from("f16"))]
    cache_type_k: String,
    #[arg(long)]
    grammar: Option<String>,
    #[arg(long, default_value_t = false)]
    ignore_eos: bool,
    #[arg(long, default_value_t = String::from("chatml"))]
    chat_template_name: String, 
}
fn get_config_path() -> anyhow::Result<PathBuf>  {
    if let Some(proj_dirs) = ProjectDirs::from("com", "jsonmen", "chryzantema") {
        let config_dir = proj_dirs.config_dir();
        if !config_dir.exists() {
            fs::create_dir_all(config_dir)?;
        }
        return Ok(config_dir.to_path_buf());
    } else {
        bail!("no valid home directory path could be retrieved from the operating system");
    }
}
impl ModelMeta { 
    pub fn get_model_meta_from_config(model_name: &str) -> anyhow::Result<Self> {
        let mut file_path = get_config_path()?;
        file_path = file_path.join("models.json");
        let models: HashMap<String, ModelMeta> = if file_path.exists() {
            let data = fs::read_to_string(&file_path)?;
            serde_json::from_str(&data).unwrap_or_default()
        } else {
            HashMap::new()
        };
        models
            .get(model_name)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Model '{}' isn't created", model_name))
    }
    fn get_model_params(&self) -> LlamaModelParams {
        let mut params = LlamaModelParams::default()
            .with_main_gpu(self.main_gpu_index)
            .with_split_mode(LlamaSplitMode::None)
            .with_use_mlock(self.mlock);

        if self.n_gpu_layers >= 0 {
            params = params.with_n_gpu_layers(self.n_gpu_layers.try_into().unwrap_or(0));
        }

        params
    }
    fn get_ctx_params(&self) -> LlamaContextParams {
        let mut params = LlamaContextParams::default();
        if let Some(ctx) = self.context_size {
            if let Some(nz_ctx) = NonZeroU32::new(ctx) {
                params = params.with_n_ctx(Some(nz_ctx));
            }
        }

        // 2. Batch Sizes
        params = params.with_n_batch(self.batch_size);
        params = params.with_n_ubatch(self.physical_batch_size);

        // 3. CPU Threads (Optional override)
        if let Some(threads) = self.number_of_cpu_threads {
            let thread_count = i32::try_from(threads).unwrap_or(4);
            params = params.with_n_threads(thread_count);
            params = params.with_n_threads_batch(thread_count);        
        }

        // 4. Flash Attention (Optional override)
        if let Some(flash) = self.flash_attn {
            params = params.with_flash_attention_policy(flash.try_into().expect("Value out of range for a C integer!"));
        }

        params
    }
    fn get_sampler(&self) -> LlamaSampler {
        println!("Sampler Params: {:?}", vec![self.repeat_last_n as f32, self.repeat_penalty, self.frequency_penalty, self.presence_penalty, self.top_k as f32, self.top_p, self.min_p, self.temp, 42f32]);
        LlamaSampler::chain_simple([
            LlamaSampler::penalties(
                self.repeat_last_n as i32,
                self.repeat_penalty,
                self.frequency_penalty,
                self.presence_penalty
            ),
            LlamaSampler::top_k(self.top_k as i32),
            LlamaSampler::top_p(self.top_p, 1),
            LlamaSampler::min_p(self.min_p, 1),
            LlamaSampler::temp(self.temp),
            LlamaSampler::dist(42),
        ])
    }
}
pub struct LlamaContextSend<'a>(pub LlamaContext<'a>);
pub struct LlamaSamplerSend(pub LlamaSampler);

// SAFETY: llama.cpp contexts are generally thread-safe for single-threaded 
// access. We are telling Tokio it's okay to move this between threads.
unsafe impl<'a> Send for LlamaContextSend<'a> {}
unsafe impl<'a> Sync for LlamaContextSend<'a> {}

// SAFETY: We are telling the compiler that it's safe to send this between threads.
unsafe impl Send for LlamaSamplerSend {}
unsafe impl Sync for LlamaSamplerSend {}

#[self_referencing]
pub struct LlamaSession {
    pub model_name: String,
    pub active_model: LlamaModel,
    pub active_config: ModelMeta,
    pub active_sampler: LlamaSamplerSend,
    pub history: Vec<LlamaChatMessage>,
    pub n_past: i32,
    #[borrows(active_model)]
    #[not_covariant] 
    pub active_context: LlamaContextSend<'this>,
}
pub struct LlamaCpp {
    backend: LlamaBackend, 
    active_sessions: HashMap<String, LlamaSession>,
    default_model_key: Option<String>,
}
impl Default for LlamaCpp {
    fn default() -> Self {
        Self {
            backend: LlamaBackend::init().expect("Backend wasn't created"),
            active_sessions: HashMap::new(),
            default_model_key: None,
        }
    }
}

#[async_trait]
impl Petal for LlamaCpp {
    /// Routes incoming system events to specific Ollama logic
    async fn handle_event(&mut self, event: EventKind) -> anyhow::Result<Types> {
        match event {
            EventKind::AiEvent(ai_event) => {
                match ai_event.payload {
                    Types::ChatMessage {role, message} => match ai_event.event_name.as_str() {
                        "ask" => {
                            let target_model = {
                                if &ai_event.model_name == "default" {
                                    &self.default_model_key.clone().ok_or_else(|| anyhow::anyhow!("No model loaded within session"))?
                                } else {
                                    &ai_event.model_name
                                }
                            };
                            if let Some(session) = &mut self.active_sessions.get_mut(target_model) {
                                let result_text = session.with_mut(|mut fields| -> anyhow::Result<String> {
                                    let model = fields.active_model;
                                    let sampler = &mut fields.active_sampler.0;
                                    let ctx = &mut fields.active_context.0;
                                    let n_past = &mut fields.n_past;
                                    let history = fields.history;
                                    let config = fields.active_config;

                                    let template = LlamaChatTemplate::new(&config.chat_template_name)?;
                                    let is_history_empty = history.is_empty();

                                    if  is_history_empty {
                                        history.push(LlamaChatMessage::new("system".to_string(), config.system_prompt.clone())?);
                                    }
                                    history.push(LlamaChatMessage::new(role, message)?);

                                    let prompt;
                                    if  is_history_empty {
                                        prompt = model.apply_chat_template(&template, history, true)?;
                                    } else {
                                        let last_prompt = &history[history.len() - 1..];
                                        prompt = model.apply_chat_template(&template, last_prompt, true)?;
                                    }


                                    let tokens = model.str_to_token(&prompt, AddBos::Never)
                                        .with_context(|| "failed to tokenize prompt")?;

                                    let mut batch = LlamaBatch::new(2048, 1);
                                    let last_index = tokens.len() - 1;

                                    for (i, &token) in tokens.iter().enumerate() {
                                        sampler.accept(token);
                                        batch.add(token, **n_past + i as i32, &[0], i == last_index)?;
                                    }

                                    ctx.decode(&mut batch).with_context(|| format!("initial decode failed, n_ctx: {}", ctx.n_ctx()))?;
                                    **n_past += batch.n_tokens();

                                    let mut decoder = encoding_rs::UTF_8.new_decoder();
                                    let mut response_text = String::new();
                                    let n_ctx = ctx.n_ctx();

                                    while (**n_past).try_into().unwrap_or(0) < n_ctx {
                                        let next_token = sampler.sample(ctx, batch.n_tokens() - 1);
                                        sampler.accept(next_token);

                                        if model.is_eog_token(next_token) {
                                            break;
                                        } 
                                        let output_piece = model.token_to_piece(next_token, &mut decoder, true, None)?;
                                        response_text.push_str(&output_piece);
                                        batch.clear();
                                        batch.add(next_token, **n_past, &[0], true)?;
                                        ctx.decode(&mut batch).with_context(|| "failed to eval next token")?;
                                        **n_past += 1;
                                    }
                                    // println!("N Context: {}, N Past: {}, seq 0: {}", n_ctx, **n_past, ctx.kv_cache_seq_pos_max(0));

                                    history.push(LlamaChatMessage::new("assistant".to_string(), response_text.clone())?);
                                    // println!("[DEBUG] Full Prompt: {:?}", model.apply_chat_template(&template, history, true)); 
                                    Ok(response_text)
                                })?;

                                return Ok(Types::Message(result_text));

                            } else {
                                return Ok(Types::ErrorMessage("No session loaded".to_string()));
                            }
                        },
                        _ => Ok(Types::ErrorMessage("Wrong event name".to_string())),
                    },
                    Types::Message(message) => match ai_event.event_name.as_str() {
                        "load" => {
                            if self.default_model_key.is_none() {
                                self.default_model_key = Some(ai_event.model_name.clone());
                            }
                            let mut in_session_name = ai_event.model_name.clone();
                            let model_meta = ModelMeta::get_model_meta_from_config(&ai_event.model_name)?;

                            let model_params = model_meta.get_model_params();
                            let ctx_params = model_meta.get_ctx_params();
                            let sampler = LlamaSamplerSend(model_meta.get_sampler());

                            let model = LlamaModel::load_from_file(&self.backend, model_meta.path.clone(), &model_params)?;
                            let backend_ref = &self.backend;

                            let session = LlamaSessionBuilder {
                                model_name: ai_event.model_name.clone(),
                                active_model: model,
                                active_config: model_meta,
                                active_sampler: sampler,
                                history: Vec::new(),
                                n_past: 0,
                                active_context_builder: move |model_ref| {
                                    let ctx = model_ref
                                        .new_context(backend_ref, ctx_params)
                                        .expect("unable to create the llama_context");
                                    LlamaContextSend(ctx)
                                },
                            }.build();
                            let mut i = 1;

                            while self.active_sessions.contains_key(&in_session_name) {
                                in_session_name = format!("{}--{}", &ai_event.model_name, i);
                                i += 1;
                            }

                            self.active_sessions.insert(in_session_name, session);
                            Ok(Types::Message(message))
                        },
                        "unload" => {
                            if let Some(_) = self.active_sessions.remove(&ai_event.model_name) {
                                Ok(Types::Message(message))
                            } else {
                                Ok(Types::ErrorMessage(format!("No model with name '{}' within session", ai_event.model_name)))
                            }
                        },
                        "create" => {
                            Ok(Types::Message(message))
                        },
                        "create_failed" => {
                            Ok(Types::ErrorMessage(message))
                        },
                        "get_models" => {
                            if self.active_sessions.is_empty() {
                                return Ok(Types::ErrorMessage("No active model in this session".to_string()));
                            }

                            let formatted_entries: Vec<(String, String)> = self.active_sessions
                                .iter()
                                .map(|(k, v)| {
                                    let mut display_key = k.to_string();

                                    // Check if this is the default model
                                    if Some(k) == self.default_model_key.as_ref() {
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
                                .max("Model in-session name".len()); 
                            // Build the String buffer
                            let mut output = String::new();

                            // Header
                            output.push_str(&format!("{:width$} | {}\n", "Model in-session name", "Model config name", width = max_key_len));

                            // Separator line (e.g., "----------+-------")
                            output.push_str(&"-".repeat(max_key_len));
                            output.push_str("-+-");
                            output.push_str(&"-".repeat("Model config name".len()));
                            output.push_str("\n");

                            // Rows
                            for (k, v) in formatted_entries {
                                output.push_str(&format!("{:width$} | {}\n", k, v, width = max_key_len));
                            }

                            Ok(Types::Message(output))
                        }

                        _ => Ok(Types::ErrorMessage("Wrong event name".to_string())),
                    },
                    Types::ErrorMessage(error_message) => Ok(Types::ErrorMessage(error_message)),
                    //_ => Ok(Types::ErrorMessage("Wrong data type".to_string())),
                }
            }
            _ => Ok(Types::ErrorMessage("Wrong event type".to_string())),
        }
    }

    fn supported_events(&self) -> Vec<String> {
        vec!["ask".to_string(), "load".to_string(), "unload".to_string()]
    }
    fn kind(&self) -> PetalKind {
        PetalKind::Ai
    }
}

/// The CLI definition for the llama-cpp petal
#[derive(Default)]
pub struct LlamaCppCli;

impl PetalCli for LlamaCppCli {
    /// Defines the 'llama-cpp' subcommand for the main CLI
    fn build_command(&self) -> Command {
        let mut create_subcommand = Command::new("create")
            .about("Create a model entry from a remote repo or local path")
            .args([
                clap::Arg::new("model_name")
                .required(true)
                .help("Internal identifier for the model"),

                // HuggingFace Args
                clap::Arg::new("repo")
                .long("repo")
                .help("HuggingFace repo: 'username/repo_name'"),

                clap::Arg::new("filename")
                .long("filename")
                .help("The .gguf filename in the HF repo")
                .requires("repo"), // filename needs repo

                // Local Path Arg
                clap::Arg::new("path")
                .long("path")
                .help("Direct path to a local .gguf file")
                .conflicts_with("repo"), // path cannot be used with repo
            ])
                // This group ensures that the user provides either --path OR --repo
                .group(clap::ArgGroup::new("input_source")
                    .args(["path", "repo"])
                    .required(true));

        create_subcommand = ModelMeta::augment_args(create_subcommand);

        Command::new("llama-cpp")
            .about("Interaction with llama.cpp").subcommands([
                create_subcommand,
                clap::Command::new("load").arg(
                    clap::Arg::new("model_name").required(true).help("Name of the model to load")
                ),
                clap::Command::new("unload").arg(
                    clap::Arg::new("model_name").required(true).help("Name of the model to unload")
                ),
                clap::Command::new("ask").args([
                    clap::Arg::new("prompt").required(true).help("Prompt"),
                    clap::Arg::new("model").help("Name of the model to respond"),
                ]),
                clap::Command::new("list")//.help("List of avaiable models in session")
            ])
    }

    /// Converts the user's CLI input into a system-wide Event
    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<EventKind> {
        let handle = Handle::current();
        if let Some(create_matches) = matches.subcommand_matches("create") {
            let model_name = create_matches.get_one::<String>("model_name")?;
            let mut meta = ModelMeta::from_arg_matches(create_matches).ok()?;

            // Logic Switch: Local Path vs Remote Repo
            let final_path = if let Some(local_path_str) = create_matches.get_one::<String>("path") {
                let path = PathBuf::from(local_path_str);
                if !path.exists() {
                    return Some(LlmEvent {
                        petal_name: "llama-cpp".to_string(),
                        event_name: "create_failed".to_string(),
                        model_name: model_name.clone(),
                        payload: Types::Message(format!("Local path does not exist: {}", local_path_str)),
                    }.into());
                }
                path
            } else {
                // It's a HuggingFace repo (enforced by ArgGroup)
                let repo_id = create_matches.get_one::<String>("repo")?;
                let filename = create_matches.get_one::<String>("filename")?;

                let api = Api::new().ok()?;
                let hf_repo = api.model(repo_id.to_string());

                let download_result = tokio::task::block_in_place(|| {
                    handle.block_on(async { hf_repo.get(filename).await })
                });

                match download_result {
                    Ok(path) => path,
                    Err(err) => {
                        return Some(LlmEvent {
                            petal_name: "llama-cpp".to_string(),
                            event_name: "create_failed".to_string(),
                            model_name: model_name.clone(),
                            payload: Types::Message(format!("HF Download failed: {err}")),
                        }.into());
                    }
                }
            };

            // Assign the resolved path (local or downloaded) to meta
            meta.path = final_path;

            // Save to models.json (Logic remains the same)
            let proj_dirs = ProjectDirs::from("com", "jsonmen", "chryzantema")?;
            let config_dir = proj_dirs.config_dir();
            fs::create_dir_all(config_dir).ok()?;
            let file_path = config_dir.join("models.json");

            let mut models: HashMap<String, ModelMeta> = if file_path.exists() {
                let data = fs::read_to_string(&file_path).ok()?;
                serde_json::from_str(&data).unwrap_or_default()
            } else {
                HashMap::new()
            };

            models.insert(model_name.clone(), meta);
            let serialized = serde_json::to_string_pretty(&models).ok()?;
            fs::write(file_path, serialized).ok()?;

            return Some(LlmEvent {
                petal_name: "llama-cpp".to_string(),
                event_name: "create".to_string(),
                model_name: model_name.clone(),
                payload: Types::Message("Model successfully registered".to_string()),
            }.into());
        }
        if let Some(load_matches) = matches.subcommand_matches("load") {
            let model_name = load_matches.get_one::<String>("model_name")?;

            return Some(LlmEvent {
                petal_name: "llama-cpp".to_string(),
                event_name: "load".to_string(),
                model_name: model_name.clone(),
                payload: Types::Message(format!("Model {} is loaded", model_name)),
            }.into());
        }

        if let Some(unload_matches) = matches.subcommand_matches("unload") {
            let model_name = unload_matches.get_one::<String>("model_name")?;

            return Some(LlmEvent {
                petal_name: "llama-cpp".to_string(),
                event_name: "unload".to_string(),
                model_name: model_name.clone(),
                payload: Types::Message(format!("Model {} has been unloaded", model_name)),
            }.into());
        }
        if let Some(ask_matches) = matches.subcommand_matches("ask") {
            let prompt = ask_matches.get_one::<String>("prompt")?;

            let model_name = match ask_matches.get_one::<String>("model") {
                Some(name) => name.to_string(),
                None => String::from("default"),
            };

            return Some(LlmEvent {
                petal_name: "llama-cpp".to_string(),
                event_name: "ask".to_string(),
                model_name,
                payload: Types::ChatMessage {role: "user".to_string(), message: prompt.to_string()},
            }.into());
        }
        if let Some(_) = matches.subcommand_matches("list") {
            return Some(LlmEvent {
                petal_name: "llama-cpp".to_string(),
                event_name: "get_models".to_string(),
                model_name: "none".to_string(),
                payload: Types::Message(String::new()),
            }.into());
        }
        None
    } 
}
