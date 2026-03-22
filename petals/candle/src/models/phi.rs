// Some of the quantized phi models not working with this library so i give up and eventually i try to mess arround with
// qwen and hope it will work fine
use super::{InferenceTextModel, ModelMeta, ChatMessage, apply_chat_template, hub_load_safetensors};
use anyhow::{Error as E, Result};
use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::generation::LogitsProcessor;
use candle_transformers::models::mixformer::{
    Config as MixFormerConfig, MixFormerSequentialForCausalLM as MixFormer,
};
use candle_transformers::models::phi::{Config as PhiConfig, Model as PhiModel};
use candle_transformers::models::phi3::{Config as Phi3Config, Model as Phi3Model};
use candle_transformers::models::quantized_phi3::ModelWeights as QuantizedPhi3;
use candle_transformers::models::quantized_mixformer::MixFormerSequentialForCausalLM as QMixFormer;
use hf_hub::{
    Repo, RepoType,
    api::tokio::{Api, ApiRepo},
};
use candle_core::quantized::gguf_file;
use std::path::PathBuf;
use tokenizers::Tokenizer;

pub enum Model {
    MixFormer(MixFormer),
    Phi(PhiModel),
    Phi3(Phi3Model),
    Quantized(QMixFormer),
    QuantizedPhi3(QuantizedPhi3),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PhiConf {
    Phi1,
    Phi1_5,
    Phi2,
    Phi3Mini,
    Phi3Medium,
    Phi4Mini,
    PuffinPhi2,
    PhiHermes,
}

impl PhiConf {
    /// Maps the string ID to the Enum variant
    pub fn from_id(id: &str) -> anyhow::Result<Self> {
        match id {
            "phi1" => Ok(Self::Phi1),
            "phi1.5" => Ok(Self::Phi1_5),
            "phi2" => Ok(Self::Phi2),
            "phi3-mini" => Ok(Self::Phi3Mini),
            "phi3-medium" => Ok(Self::Phi3Medium),
            "phi4-mini" => Ok(Self::Phi4Mini),
            "puffin-phi2" => Ok(Self::PuffinPhi2),
            "phi-hermes" => Ok(Self::PhiHermes),
            _ => Err(anyhow::anyhow!("Model '{}' is not supported", id)),
        }
    }

    /// Returns all file and repo metadata
    pub fn get_meta(&self, quantized: bool) -> ModelMeta {
        // --- Shared Templates ---
        // Phi-3 (Instruction versions)
        let phi3_template = "{% for message in messages %}{% if message['role'] == 'system' %}{{'<|system|>\n' + message['content'] + '<|end|>\n'}}{% elif message['role'] == 'user' %}{{'<|user|>\n' + message['content'] + '<|end|>\n'}}{% elif message['role'] == 'assistant' %}{{'<|assistant|>\n' + message['content'] + '<|end|>\n'}}{% endif %}{% endfor %}{% if add_generation_prompt %}{{ '<|assistant|>\n' }}{% endif %}";

        // Phi-4 (Instruction versions)
        let phi4_template = "{% for message in messages %}{% if message['role'] == 'system' and 'tools' in message and message['tools'] is not none %}{{ '<|' + message['role'] + '|>' + message['content'] + '<|tool|>' + message['tools'] + '<|/tool|>' + '<|end|>' }}{% else %}{{ '<|' + message['role'] + '|>' + message['content'] + '<|end|>' }}{% endif %}{% endfor %}{% if add_generation_prompt %}{{ '<|assistant|>' }}{% else %}{{ eos_token }}{% endif %}";


        // Puffin and Hermes (Alpaca-based)
        let alpaca_template = "{% for message in messages %}{% if message['role'] == 'user' %}{{'### Instruction:\n' + message['content'] + '\n\n'}}{% elif message['role'] == 'assistant' %}{{'### Response:\n' + message['content'] + '\n\n'}}{% endif %}{% endfor %}{% if add_generation_prompt %}{{'### Response:\n'}}{% endif %}";

        // Phi-1, 1.5, 2 (Base models / simple labels)
        let base_template = "{% for message in messages %}{% if message['role'] == 'user' %}{{'Instruct: ' + message['content'] + '\n'}}{% elif message['role'] == 'assistant' %}{{'Output: ' + message['content'] + '\n'}}{% endif %}{% endfor %}{% if add_generation_prompt %}{{'Output: '}}{% endif %}";

        let chat_template = match self {
            Self::Phi3Mini | Self::Phi3Medium => phi3_template,
            Self::Phi4Mini => phi4_template,
            Self::PuffinPhi2 | Self::PhiHermes => alpaca_template,
            _ => base_template,
        };

        if quantized {
            return match self { 
                Self::Phi1 => ModelMeta { 
                    repo: "lmz/candle-quantized-phi", 
                    revision: "main", 
                    model_file: "model-v1-q4k.gguf", 
                    tokenizer_file: "tokenizer.json",
                    context_len: 2048,
                    config_file: None,
                    chat_template
                },
                Self::Phi1_5 => ModelMeta { 
                    repo: "lmz/candle-quantized-phi", 
                    revision: "main", 
                    model_file: "model-q4k.gguf", 
                    tokenizer_file: "tokenizer.json",
                    context_len: 2048,
                    config_file: None,
                    chat_template
                },
                Self::Phi2 => ModelMeta {
                    repo: "lmz/candle-quantized-phi", 
                    revision: "main", 
                    model_file: "model-v2-q4k.gguf", 
                    tokenizer_file: "tokenizer.json",
                    context_len: 2048,
                    config_file: None,
                    chat_template
                }, 
                Self::Phi3Mini => ModelMeta { 
                    repo: "microsoft/Phi-3-mini-4k-instruct-gguf", 
                    revision: "main", 
                    model_file: "Phi-3-mini-4k-instruct-q4.gguf", 
                    tokenizer_file: "tokenizer.json",
                    context_len: 4096,
                    config_file: None,
                    chat_template
                },
                Self::Phi3Medium => ModelMeta { 
                    repo: "bartowski/Phi-3-medium-4k-instruct-GGUF", 
                    revision: "main", 
                    model_file: "Phi-3-medium-4k-instruct-Q4_K_L.gguf", 
                    tokenizer_file: "tokenizer.json",
                    context_len: 4096,
                    config_file: None,
                    chat_template
                },
                Self::Phi4Mini => ModelMeta { 
                    repo: "jsonmen/Phi-4-mini-instruct-Q4", 
                    revision: "main", 
                    model_file: "model_q4_k_m.gguf", 
                    tokenizer_file: "tokenizer.json",
                    context_len: 128_000,
                    config_file: None,
                    chat_template
                },
                Self::PuffinPhi2 => ModelMeta { 
                    repo: "lmz/candle-quantized-phi", 
                    revision: "main", 
                    model_file: "model-puffin-phi-v2-q4k.gguf", 
                    tokenizer_file: "tokenizer-puffin-phi-v2.json",
                    context_len: 2048,
                    config_file: None,
                    chat_template
                },
                Self::PhiHermes => ModelMeta { 
                    repo: "lmz/candle-quantized-phi", 
                    revision: "main", 
                    model_file: "model-phi-hermes-1_3B-q4k.gguf", 
                    tokenizer_file: "tokenizer-puffin-phi-v2.json",
                    context_len: 2048,
                    config_file: None,
                    chat_template
                },
            }; 
        }

        match self {
            Self::Phi1 => ModelMeta { 
                repo: "microsoft/phi-1", 
                revision: "refs/pr/8", 
                model_file: "model.safetensors", 
                tokenizer_file: "tokenizer.json",
                context_len: 2048,
                config_file: Some("config.json"),
                chat_template
            },
            Self::Phi1_5 => ModelMeta { 
                repo: "microsoft/phi-1_5", 
                revision: "refs/pr/73", 
                model_file: "model.safetensors", 
                tokenizer_file: "tokenizer.json",
                context_len: 2048,
                config_file: Some("config.json"),
                chat_template
            },
            Self::Phi2 => ModelMeta { 
                repo: "microsoft/phi-2", 
                revision: "main", 
                model_file: "model.safetensors.index.json", 
                tokenizer_file: "tokenizer.json",
                context_len: 2048,
                config_file: Some("config.json"),
                chat_template
            }, 
            Self::Phi3Mini => ModelMeta { 
                repo: "microsoft/Phi-3-mini-4k-instruct", 
                revision: "main", 
                model_file: "model.safetensors.index.json", 
                tokenizer_file: "tokenizer.json",
                context_len: 4096,
                config_file: Some("config.json"),
                chat_template
            },
            Self::Phi3Medium => ModelMeta { 
                repo: "microsoft/Phi-3-medium-4k-instruct", 
                revision: "main", 
                model_file: "model.safetensors.index.json", 
                tokenizer_file: "tokenizer.json",
                context_len: 4096,
                config_file: Some("config.json"),
                chat_template
            },
            Self::Phi4Mini => ModelMeta { 
                repo: "microsoft/Phi-4-mini-instruct", 
                revision: "main", 
                model_file: "model.safetensors.index.json", 
                tokenizer_file: "tokenizer.json",
                context_len: 128_000,
                config_file: Some("config.json"),
                chat_template
            },
            Self::PuffinPhi2 => ModelMeta { 
                repo: "lmz/candle-quantized-phi", 
                revision: "main", 
                model_file: "model-puffin-phi-v2.safetensors", 
                tokenizer_file: "tokenizer-puffin-phi-v2.json",
                context_len: 2048,
                config_file: Some("config.json"),
                chat_template
            },
            Self::PhiHermes => ModelMeta { 
                repo: "lmz/candle-quantized-phi", 
                revision: "main", 
                model_file: "model-phi-hermes-1_3B.safetensors", 
                tokenizer_file: "tokenizer-puffin-phi-v2.json",
                context_len: 2048,
                config_file: Some("config.json"),
                chat_template
            },
        }
    }
    pub async fn get_filenames(&self, repo: ApiRepo, meta: ModelMeta) -> anyhow::Result<Vec<PathBuf>> {
        if meta.model_file.ends_with(".json") {
            Ok(hub_load_safetensors(&repo, meta.model_file).await?)
        } else {
            Ok(vec![repo.get(meta.model_file).await?])
        }
    }

    /// Building the "Full" model
    pub async fn instantiate(&self, repo: ApiRepo, meta: ModelMeta, dtype: DType, device: &Device) -> anyhow::Result<Model> {
        let config_file = match meta.config_file {
            Some(file) => file,
            None => unreachable!(),
        };
        let config_path = repo.get(config_file).await?;
        let config_json = std::fs::read_to_string(config_path)?;
        let filenames = self.get_filenames(repo, meta).await?;

        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&filenames, dtype, device)? };

        match self {
            Self::Phi1 | Self::Phi1_5 | Self::Phi2 => {
                let config: PhiConfig = serde_json::from_str(&config_json)?;
                Ok(Model::Phi(PhiModel::new(&config, vb)?))
            }
            Self::Phi3Mini | Self::Phi3Medium | Self::Phi4Mini => {
                let config: Phi3Config = serde_json::from_str(&config_json)?;
                Ok(Model::Phi3(Phi3Model::new(&config, vb)?))
            } 
            Self::PuffinPhi2 | Self::PhiHermes => {
                let config = if matches!(self, Self::PhiHermes) { MixFormerConfig::phi_hermes_1_3b() } else { MixFormerConfig::puffin_phi_v2() };
                Ok(Model::MixFormer(MixFormer::new(&config, vb)?))
            }
        }
    }

    /// Building the "Quantized" model (GGUF)
    pub async fn instantiate_quantized(&self, repo: ApiRepo, meta: ModelMeta, device: &Device) -> anyhow::Result<Model> {
        let filenames = self.get_filenames(repo, meta).await?;
        match self {
            Self::Phi3Mini | Self::Phi3Medium | Self::Phi4Mini => {
                let mut file = std::fs::File::open(&filenames[0])?;
                let gguf_content = gguf_file::Content::read(&mut file).map_err(|e| e.with_path(&filenames[0]))?; 
                let model = QuantizedPhi3::from_gguf(
                        false,
                        gguf_content,
                        &mut file,
                        device,
                )?;
                Ok(Model::QuantizedPhi3(model))
            },
            _ => {
                let config = match self {
                    Self::Phi1 => MixFormerConfig::v1(),
                    Self::Phi1_5 => MixFormerConfig::v1_5(),
                    Self::Phi2 => MixFormerConfig::v2(),
                    Self::PuffinPhi2 => MixFormerConfig::puffin_phi_v2(),
                    Self::PhiHermes => MixFormerConfig::phi_hermes_1_3b(),
                    _ => unreachable!(),
                };
                let vb = candle_transformers::quantized_var_builder::VarBuilder::from_gguf(&filenames[0], device)?;
                let model = match self {
                    Self::Phi2 => QMixFormer::new_v2(&config, vb)?,
                    _ => QMixFormer::new(&config, vb)?,
                };
                Ok(Model::Quantized(model))
            }
        } 
    }
}

pub struct Phi {
    model: Option<Model>,
    tokenizer: Option<Tokenizer>,
    device: Device,
    pos: usize,
    conf: Option<PhiConf>,
    pub quantized: bool,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub seed: u64,
    pub repeat_penalty: f32,
    pub repeat_last_n: usize,
}

impl Phi {
    pub fn new(cpu: bool) -> Self {
        Self {
            model: None,
            tokenizer: None,
            device: if cpu { Device::Cpu } else { Device::cuda_if_available(0).unwrap_or(Device::Cpu) },
            pos: 0,
            conf: None,
            quantized: true,
            temperature: Some(0.0),
            top_p: Some(0.9),
            seed: 42,
            repeat_penalty: 1.1,
            repeat_last_n: 64,
        }
    }
}

#[async_trait::async_trait]
impl InferenceTextModel for Phi {
    async fn load_model(&mut self, model_id: &str, device: Option<Device>) -> anyhow::Result<()> {
        if let Some(d) = device { self.device = d; }

        // 1. Get the "Recipe"
        let conf = PhiConf::from_id(model_id)?;
        self.conf = Some(conf);
        let meta = conf.get_meta(self.quantized);

        // 2. Prepare the Repo
        let api = Api::new().map_err(E::msg)?;
        let repo = api.repo(Repo::with_revision(
                meta.repo.to_string(), 
                RepoType::Model, 
                meta.revision.to_string()
        ));

        // 3. Load Tokenizer (using the filename from our map)
        let tokenizer_path = repo.get(meta.tokenizer_file).await?;
        self.tokenizer = Some(Tokenizer::from_file(tokenizer_path).map_err(E::msg)?);
        // 4. Load Model Weights 

        // 5. Instantiate the specific Model struct
        if self.quantized {
            self.model = Some(conf.instantiate_quantized(repo, meta, &self.device).await?);
        } else {
            let dtype = match conf {
                PhiConf::Phi3Mini | PhiConf::Phi3Medium | PhiConf::Phi4Mini => self.device.bf16_default_to_f32(),
                _ => DType::F32,
            };
            self.model = Some(conf.instantiate(repo, meta, dtype, &self.device).await?);
        }

        Ok(())
    }

    fn forward(&mut self, prompt: String) -> Result<String> {
        let eos_token = self.eos_token_id();
        let device = self.device.clone();
        let seed = self.seed;
        let temp = self.temperature;
        let top_p = self.top_p;
        let repeat_penalty = self.repeat_penalty;
        let repeat_last_n = self.repeat_last_n;

        let model = self.model.as_mut().ok_or(E::msg("Model not loaded"))?;
        let tok = self.tokenizer.as_mut().ok_or(E::msg("Tokenizer not loaded"))?;
        let conf = self.conf.ok_or(E::msg("Config isn't loaded"))?;

        let mut logits_processor = LogitsProcessor::new(seed, temp, top_p);
        
        let messages = if self.pos == 0 {
            vec![
                ChatMessage { role: "system".into(), content: "You are helpful assistant".to_string() },
                ChatMessage { role: "user".into(), content: prompt },
            ]
        } else {
            vec![
                ChatMessage { role: "user".into(), content: prompt },
            ]
        };

        let eos_token_str = tok.id_to_token(eos_token).ok_or(E::msg("Incorrect EOS token"))?;        


        // 3. Apply the template
        let meta = conf.get_meta(true);
        let sample_len = meta.context_len;
        let prompt = apply_chat_template(&meta, messages, true, eos_token_str.as_str())?;

        // 4. Encode (Note: add_special_tokens is false because template handles it)
        let tokenized_prompt = tok.encode(prompt, false).map_err(E::msg)?;
        let mut tokens = tokenized_prompt.get_ids().to_vec();
        let mut response_tokens = Vec::new();

        for index in 0..sample_len {
            let context_size = if index > 0 { 1 } else { tokens.len() };
            let ctxt = if index > 0 {
                &tokens[tokens.len() - 1..]
            } else {
                &tokens[..]
            };

            let input = Tensor::new(ctxt, &device)?.unsqueeze(0)?;
            println!("Input shape: {:?}, Pos: {}", input.dims(), self.pos);

            let logits = match model {
                Model::MixFormer(m) => m.forward(&input)?,
                Model::Phi(m) => m.forward(&input)?,
                Model::Quantized(m) => m.forward(&input)?,
                Model::Phi3(m) => {
                    let logits = m.forward(&input, self.pos)?;
                    let seq_len = logits.dim(1)?; 
                    logits.i((.., seq_len - 1, ..))?
                },
                Model::QuantizedPhi3(m) => {
                    let logits = m.forward(&input, self.pos)?;
                    let seq_len = logits.dim(1)?; 
                    logits.i((.., seq_len - 1, ..))?
                }
            };
            let logits = logits.squeeze(0)?.to_dtype(DType::F32)?;
            let logits = if repeat_penalty == 1. {
                logits
            } else {
                let start_at = tokens.len().saturating_sub(repeat_last_n);
                candle_transformers::utils::apply_repeat_penalty(
                    &logits,
                    repeat_penalty,
                    &tokens[start_at..],
                )?
            };

            self.pos += context_size;

            let next_token = logits_processor.sample(&logits)?;
            tokens.push(next_token);
            response_tokens.push(next_token);


            if next_token == eos_token {
                break;
            }
        }
        let Ok(response) = tok.decode(&response_tokens, true) else {
            panic!("Tokenizer Error")
        };
        Ok(response)
    }

    fn eos_token_id(&self) -> u32 {
        self.tokenizer
            .as_ref()
            .and_then(|t| t.get_vocab(true).get("<|end|>").copied())
            .unwrap_or(50256)
    }

    fn reset_cache(&mut self) {
        if let Some(model) = &mut self.model {
            match model {
                Model::MixFormer(m) => m.clear_kv_cache(),
                Model::Phi(m) => m.clear_kv_cache(),
                Model::Phi3(m) => m.clear_kv_cache(),
                Model::Quantized(m) => m.clear_kv_cache(),
                Model::QuantizedPhi3(_) => {self.pos = 0},
            }
        }
    }
}
