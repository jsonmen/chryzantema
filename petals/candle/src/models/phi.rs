use super::{InferenceTextModel, hub_load_safetensors};
use anyhow::{Error as E, Result};
use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::generation::LogitsProcessor;
use candle_transformers::models::mixformer::{
    Config as MixFormerConfig, MixFormerSequentialForCausalLM as MixFormer,
};
use candle_transformers::models::phi::{Config as PhiConfig, Model as PhiModel};
use candle_transformers::models::phi3::{Config as Phi3Config, Model as Phi3Model};
use candle_transformers::models::quantized_mixformer::MixFormerSequentialForCausalLM as QMixFormer;
use hf_hub::{
    Repo, RepoType,
    api::sync::Api,
};
use tokenizers::Tokenizer;


enum Model {
    MixFormer(MixFormer),
    Phi(PhiModel),
    Phi3(Phi3Model),
    Quantized(QMixFormer),
}

pub struct Phi {
    model: Option<Model>,
    tokenizer: Option<Tokenizer>,
    device: Device,
    pub quantized: bool,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub seed: u64,
    pub sample_len: usize,
    pub repeat_penalty: f32,
    pub repeat_last_n: usize,
}

impl Phi {
    pub fn new(cpu: bool) -> Self {
        Self {
            model: None,
            tokenizer: None,
            device: if cpu { Device::Cpu } else { Device::cuda_if_available(0).unwrap_or(Device::Cpu) },
            quantized: false,
            temperature: Some(0.0),
            top_p: None,
            seed: 299792458,
            sample_len: 100,
            repeat_penalty: 1.1,
            repeat_last_n: 64,
        }
    }
}

#[async_trait::async_trait]
impl InferenceTextModel for Phi {
    async fn load_model(&mut self, model_id: &str, device: Option<Device>) -> anyhow::Result<()> {
        if let Some(d) = device {
            self.device = d;
        }

        let api = Api::new().map_err(E::msg)?;
        let model_repo = if self.quantized {
            "lmz/candle-quantized-phi".to_string()
        } else {
            match model_id {
                "phi1" => "microsoft/phi-1".to_string(),
                "phi1.5" => "microsoft/phi-1_5".to_string(),
                "phi2" | "phi2-old" => "microsoft/phi-2".to_string(),
                "phi3-mini" => "microsoft/Phi-3-mini-4k-instruct".to_string(),
                "phi3-medium" => "microsoft/Phi-3-medium-4k-instruct".to_string(),
                "phi4-mini" => "microsoft/Phi-4-mini-instruct".to_string(),
                "puffin-phi2" | "phi-hermes" => "lmz/candle-quantized-phi".to_string(),
                _ => return Err(anyhow::anyhow!("Model not supported")),
            }
        };

        let revision = if self.quantized {
            "main".to_string()
        } else {
            match model_id {
                "phi1" => "refs/pr/8".to_string(),
                "phi1.5" => "refs/pr/73".to_string(),
                "phi2-old" => "834565c23f9b28b96ccbeabe614dd906b6db551a".to_string(),
                _ => "main".to_string(),
            }
        };

        let repo = api.repo(Repo::with_revision(model_repo, RepoType::Model, revision));
        
        let tokenizer_filename = match model_id {
            "puffin-phi2" | "phi-hermes" => repo.get("tokenizer-puffin-phi-v2.json")?,
            _ => repo.get("tokenizer.json")?,
        };

        let filenames = if self.quantized {
            match model_id {
                "phi1" => vec![repo.get("model-v1-q4k.gguf")?],
                "phi1.5" => vec![repo.get("model-q4k.gguf")?],
                "phi2" | "phi2-old" => vec![repo.get("model-v2-q4k.gguf")?],
                "puffin-phi2" => vec![repo.get("model-puffin-phi-v2-q4k.gguf")?],
                "phi-hermes" => vec![repo.get("model-phi-hermes-1_3B-q4k.gguf")?],
                _ => return Err(anyhow::anyhow!("Quantization not supported for this model")),
            }
        } else {
            match model_id {
                "phi1" | "phi1.5" => vec![repo.get("model.safetensors")?],
                "phi2" | "phi2-old" | "phi3-mini" | "phi3-medium" | "phi4-mini" => {
                    hub_load_safetensors(&repo, "model.safetensors.index.json")?
                }
                "puffin-phi2" => vec![repo.get("model-puffin-phi-v2.safetensors")?],
                "phi-hermes" => vec![repo.get("model-phi-hermes-1_3B.safetensors")?],
                _ => return Err(anyhow::anyhow!("Model not supported")),
            }
        };

        self.tokenizer = Some(Tokenizer::from_file(tokenizer_filename).map_err(E::msg)?);

        if self.quantized {
            let config = match model_id {
                "phi1" => MixFormerConfig::v1(),
                "phi1.5" => MixFormerConfig::v1_5(),
                "phi2" | "phi2-old" => MixFormerConfig::v2(),
                "puffin-phi2" => MixFormerConfig::puffin_phi_v2(),
                "phi-hermes" => MixFormerConfig::phi_hermes_1_3b(),
                _ => return Err(anyhow::anyhow!("Config not found")),
            };
            let vb = candle_transformers::quantized_var_builder::VarBuilder::from_gguf(&filenames[0], &self.device)?;
            let model = match model_id {
                "phi2" | "phi2-old" => QMixFormer::new_v2(&config, vb)?,
                _ => QMixFormer::new(&config, vb)?,
            };
            self.model = Some(Model::Quantized(model));
        } else {
            let dtype = if model_id.contains("phi3") || model_id.contains("phi4") {
                self.device.bf16_default_to_f32()
            } else {
                DType::F32
            };
            let vb = unsafe { VarBuilder::from_mmaped_safetensors(&filenames, dtype, &self.device)? };
            match model_id {
                "phi1" | "phi1.5" | "phi2" => {
                    let config_filename = repo.get("config.json")?;
                    let config: PhiConfig = serde_json::from_str(&std::fs::read_to_string(config_filename)?)?;
                    self.model = Some(Model::Phi(PhiModel::new(&config, vb)?));
                }
                "phi3-mini" | "phi3-medium" | "phi4-mini" => {
                    let config_filename = repo.get("config.json")?;
                    let config: Phi3Config = serde_json::from_str(&std::fs::read_to_string(config_filename)?)?;
                    self.model = Some(Model::Phi3(Phi3Model::new(&config, vb)?));
                }
                "phi2-old" => {
                    self.model = Some(Model::MixFormer(MixFormer::new_v2(&MixFormerConfig::v2(), vb)?));
                }
                "phi-hermes" | "puffin-phi2" => {
                    let config = if model_id == "phi-hermes" { MixFormerConfig::phi_hermes_1_3b() } else { MixFormerConfig::puffin_phi_v2() };
                    self.model = Some(Model::MixFormer(MixFormer::new(&config, vb)?));
                }
                _ => return Err(anyhow::anyhow!("Model not supported")),
            }
        };
        Ok(())
    }

    fn forward(&mut self, prompt: String) -> Result<String> {
        let eos_token = self.eos_token_id();
        let device = self.device.clone();
        let seed = self.seed;
        let temp = self.temperature;
        let top_p = self.top_p;
        let sample_len = self.sample_len;
        let repeat_penalty = self.repeat_penalty;
        let repeat_last_n = self.repeat_last_n;

        let model = self.model.as_mut().ok_or(E::msg("Model not loaded"))?;
        let tok = self.tokenizer.as_mut().ok_or(E::msg("Tokenizer not loaded"))?;

        let mut logits_processor = LogitsProcessor::new(seed, temp, top_p);
        let tokens_encoded = tok.encode(prompt, true).map_err(E::msg)?;
        let mut tokens = tokens_encoded.get_ids().to_vec();
        let prompt_len = tokens.len();

        let mut pos = 0;
        for index in 0..sample_len {
            let context_size = if index > 0 { 1 } else { tokens.len() };
            let ctxt = &tokens[tokens.len().saturating_sub(context_size)..];
            
            let input = Tensor::new(ctxt, &device)?.unsqueeze(0)?;

            let logits = match model {
                Model::MixFormer(m) => m.forward(&input)?,
                Model::Phi(m) => m.forward(&input)?,
                Model::Quantized(m) => m.forward(&input)?,
                Model::Phi3(m) => m.forward(&input, pos)?.i((.., 0, ..))?,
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

            let next_token = logits_processor.sample(&logits)?;
            tokens.push(next_token);

            if next_token == eos_token {
                break;
            }
            pos += context_size;
        }
        let Ok(response) = tok.decode(&tokens[prompt_len..], true) else {
            panic!("Tokenizer Error")
        };
        Ok(response)
    }

    fn eos_token_id(&self) -> u32 {
        self.tokenizer
            .as_ref()
            .and_then(|t| t.get_vocab(true).get("<|endoftext|>").copied())
            .unwrap_or(50256)
    }

    fn reset_cache(&mut self) {
        if let Some(model) = &mut self.model {
            match model {
                Model::MixFormer(m) => m.clear_kv_cache(),
                Model::Phi(m) => m.clear_kv_cache(),
                Model::Phi3(m) => m.clear_kv_cache(),
                Model::Quantized(m) => m.clear_kv_cache(),
            }
        }
    }
}
