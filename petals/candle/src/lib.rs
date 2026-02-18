use anyhow::anyhow;
use async_trait::async_trait;
use candle_core::{Device, IndexOp, Tensor};
use candle_transformers::generation::LogitsProcessor;
use candle_transformers::models::phi3::{self, Model};
use chryzantema_sdk::{Event, Petal, PetalCli, Types};
use tokenizers::Tokenizer;

pub struct Candle {
    pub device: Device,
    pub model: Option<Model>,
    pub tokenizer: Option<Tokenizer>,
    pub logits_processor: LogitsProcessor,
    pub default_model: String,
    pub eos_token_id: u32,
    pub max_tokens: usize,
}

impl Default for Candle {
    fn default() -> Self {
        Self {
            device: Device::cuda_if_available(0).unwrap_or(Device::Cpu),
            model: None,
            tokenizer: None,
            logits_processor: LogitsProcessor::new(1337, Some(0.7), None),
            default_model: "microsoft/Phi-3-mini-4k-instruct".to_string(),
            eos_token_id: 32000,
            max_tokens: 100,
        }
    }
}

impl Candle {
    pub async fn load_model(&mut self, repo_id: Option<String>) -> anyhow::Result<()> {
        let repo_id = repo_id.unwrap_or(self.default_model.clone());
        let api = hf_hub::api::tokio::ApiBuilder::new()
            .with_endpoint("https://huggingface.co".to_string())
            .with_progress(true)
            .build()?;
        let repo = api.model(repo_id);

        let tokenizer_path = repo.get("tokenizer.json").await?;
        let config_path = repo.get("config.json").await?;

        let weights_paths = vec![
            repo.get("model-00001-of-00002.safetensors").await?,
            repo.get("model-00002-of-00002.safetensors").await?,
        ];

        let tokenizer = Tokenizer::from_file(tokenizer_path).map_err(anyhow::Error::msg)?;
        self.tokenizer = Some(tokenizer);

        let config_str = std::fs::read_to_string(config_path)?;
        let config: phi3::Config = serde_json::from_str(&config_str)?;

        let dtype = if self.device.is_cuda() {
            candle_core::DType::F16
        } else {
            candle_core::DType::F32
        };

        let vb = unsafe {
            candle_nn::VarBuilder::from_mmaped_safetensors(&weights_paths, dtype, &self.device)?
        };

        self.model = Some(Model::new(&config, vb)?);
        println!("Phi-3 loaded from {} shards!", weights_paths.len());

        Ok(())
    }
}

#[async_trait]
impl Petal for Candle {
    async fn handle_event(&mut self, event: Event) -> anyhow::Result<Types> {
        match event.event_name.as_str() {
            "load" => {
                if let Types::Message(repo) = event.payload {
                    let repo_to_load = if repo.is_empty() { None } else { Some(repo) };
                    self.load_model(repo_to_load).await?;
                    return Ok(Types::Message("Model loaded successfully".to_string()));
                }
                Err(anyhow!("Invalid payload for load"))
            }
            "ask" => {
                let prompt = match event.payload {
                    Types::Message(p) => p,
                    _ => return Err(anyhow!("Invalid payload for ask")),
                };

                let model = self
                    .model
                    .as_mut()
                    .ok_or_else(|| anyhow!("Model not loaded"))?;
                let tokenizer = self
                    .tokenizer
                    .as_ref()
                    .ok_or_else(|| anyhow!("Tokenizer not loaded"))?;

                let prompt = format!("<|user|>\n{}<|end|>\n<|assistant|>\n", prompt);
                let tokens = tokenizer.encode(prompt, true).map_err(|e| anyhow!(e))?;
                let mut token_ids = tokens.get_ids().to_vec();
                let prompt_len = token_ids.len();

                let mut pos = 0;
                for i in 0..self.max_tokens {
                    let input_ids = if i == 0 {
                        &token_ids[..]
                    } else {
                        &token_ids[token_ids.len() - 1..]
                    };

                    let input = Tensor::new(input_ids, &self.device)?.unsqueeze(0)?;

                    let logits = model.forward(&input, pos)?;

                    let last_logit = logits.flatten_all()?.to_dtype(candle_core::DType::F32)?;

                    let next_token = self.logits_processor.sample(&last_logit)?;
                    pos += input_ids.len();

                    if next_token == self.eos_token_id {
                        break;
                    }

                    token_ids.push(next_token);
                }

                let Ok(response) = tokenizer.decode(&token_ids[prompt_len..], true) else {
                    panic!("Tokenizer Error")
                };
                Ok(Types::Message(response))
            }
            _ => Ok(Types::ErrorMessage("Unknown event name".to_string())),
        }
    }

    fn supported_events(&self) -> Vec<String> {
        vec!["ask".to_string(), "load".to_string()]
    }
}

#[derive(Default)]
pub struct CandleCli;

impl PetalCli for CandleCli {
    fn build_command(&self) -> clap::Command {
        clap::Command::new("candle")
            .about("Interaction with Candle AI")
            .subcommand(clap::Command::new("ask").arg(clap::Arg::new("prompt").required(true)))
            .subcommand(clap::Command::new("load").arg(clap::Arg::new("repo").required(false)))
    }

    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<Event> {
        if let Some(matches) = matches.subcommand_matches("ask") {
            let prompt = matches.get_one::<String>("prompt")?;
            return Some(Event {
                petal_name: "candle".to_string(),
                event_name: "ask".to_string(),
                payload: Types::Message(prompt.clone()),
            });
        }

        if let Some(matches) = matches.subcommand_matches("load") {
            let repo = matches
                .get_one::<String>("repo")
                .cloned()
                .unwrap_or_default();

            return Some(Event {
                petal_name: "candle".to_string(),
                event_name: "load".to_string(),
                payload: Types::Message(repo),
            });
        }
        None
    }
}
