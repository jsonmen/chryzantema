use async_trait::async_trait;
use chryzantema_sdk::{Event, Petal, PetalCli, Types};
use anyhow::anyhow;
use candle_core::{Device, Tensor};
use candle_transformers::generation::LogitsProcessor;
use candle_transformers::models::llama::{Llama, LlamaConfig};
use hf_hub::api::tokio::Api;
use tokenizers::Tokenizer;

pub struct Candle {
    pub device: Device,
    pub model: Option<Llama>,
    pub tokenizer: Option<Tokenizer>,
    pub logits_processor: LogitsProcessor,
    pub default_model: String,
    pub eos_token_id: u32,
    pub max_tokens: usize,
}

impl Default for Candle {
    fn default() -> Self {
        Self {
            device: Device::Cpu,
            model: None,
            tokenizer: None,
            logits_processor: LogitsProcessor::new(1337, Some(0.7), None),
            default_model: "TinyLlama/TinyLlama-1.1B-Chat-v1.0".to_string(),
            eos_token_id: 2, 
            max_tokens: 100,
        }
    }
}

impl Candle {
    pub async fn load_model(&mut self, repo_id: Option<String>) -> anyhow::Result<()> {
        let repo_id = repo_id.unwrap_or(self.default_model.clone());
        println!("Loading model: {}...", repo_id);
        
        let api = Api::new()?;
        let repo = api.model(repo_id);

        let tokenizer_path = repo.get("tokenizer.json").await?;
        let config_path = repo.get("config.json").await?;
        let weights_path = repo.get("model.safetensors").await?;

        let tokenizer = Tokenizer::from_file(tokenizer_path).map_err(anyhow::Error::msg)?;
        
        if let Some(token_id) = tokenizer.token_to_id("</s>") {
            self.eos_token_id = token_id;
        }
        self.tokenizer = Some(tokenizer);

        let config_str = std::fs::read_to_string(config_path)?;
        let config: LlamaConfig = serde_json::from_str(&config_str)?;

        let vb = unsafe {
            candle_nn::VarBuilder::from_mmaped_safetensors(
                &[weights_path],
                candle_core::DType::F32,
                &self.device,
            )?
        };

        self.model = Some(Llama::load(vb, &config)?);
        println!("Model loaded successfully!");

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

                let model = self.model.as_mut()
                    .ok_or_else(|| anyhow!("Model isn't loaded. Use 'chz candle load <repo>'."))?;
                
                let tokenizer = self.tokenizer.as_ref()
                    .ok_or_else(|| anyhow!("Tokenizer isn't loaded."))?;

                let tokens = tokenizer.encode(prompt, true)
                    .map_err(|e| anyhow!(e))?;
                
                let mut token_ids = tokens.get_ids().to_vec();

                let mut generated_text = String::new();
                
                for _ in 0..self.max_tokens {
                    let input = Tensor::new(&token_ids[..], &self.device)?.unsqueeze(0)?;
                    let logits = model.forward(&input)?;
                    
                    let logits = logits.squeeze(0)?.to_dtype(candle_core::DType::F32)?;
                    let start_at = token_ids.len().saturating_sub(1);
                    let logits = logits.get(start_at)?;

                    let next_token = self.logits_processor.sample(&logits)?;

                    if next_token == self.eos_token_id {
                        break;
                    }

                    let word = tokenizer.decode(&[next_token], true)
                          .map_err(|e| anyhow!(e))?;
                          
                    generated_text.push_str(&word);
                    token_ids.push(next_token);
                }

                Ok(Types::Message(generated_text))
            }
            _ => Ok(Types::ErrorMessage("Unknown command".to_string())),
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
            let repo = matches.get_one::<String>("repo").cloned().unwrap_or_default();
            
            return Some(Event {
                petal_name: "candle".to_string(),
                event_name: "load".to_string(),
                payload: Types::Message(repo),
            });
        }
        None
    }
}
