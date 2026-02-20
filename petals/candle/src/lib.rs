mod models;
use anyhow::anyhow;
use async_trait::async_trait;
use candle_core::Device;
use chryzantema_sdk::{Event, Petal, PetalCli, Types};
use models::ModelManager;
use std::sync::Arc;
use tokio::sync::Mutex;

pub struct Candle {
    pub model_manager: Arc<Mutex<ModelManager>>,
    pub device: Device,
}

impl Default for Candle {
    fn default() -> Self {
        Self {
            device: Device::cuda_if_available(0).unwrap_or(Device::Cpu),
            model_manager: Arc::new(Mutex::new(ModelManager::new())),
        }
    }
}

#[async_trait]
impl Petal for Candle {
    async fn handle_event(&mut self, event: Event) -> anyhow::Result<Types> {
        let model_name = event.model_name.ok_or_else(|| anyhow!("Model name missing"))?;
        
        let model_arc = {
            let mm_lock = self.model_manager.lock().await;
            mm_lock.models.get(&model_name).cloned()
        }.ok_or_else(|| anyhow!("Model not found in manager"))?;

        match event.event_name.as_str() {
            "load" => {
                if let Types::Message(model_id) = event.payload {
                    let mut model_lock = model_arc.lock().await;
                    model_lock.load_model(model_id.as_str(), Some(self.device.clone())).await?;
                    return Ok(Types::Message("Model loaded successfully".to_string()));
                }
                Err(anyhow!("Invalid payload for load"))
            }
            "ask" => {
                let prompt = match event.payload {
                    Types::Message(p) => p,
                    _ => return Err(anyhow!("Invalid payload for ask")),
                };
                
                let mut model_lock = model_arc.lock().await;
                let response = model_lock.forward(prompt)?;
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
                model_name: Some("phi".to_string()),
                payload: Types::Message(prompt.clone()),
            });
        }

        if let Some(matches) = matches.subcommand_matches("load") {
            let repo = matches.get_one::<String>("repo").cloned().unwrap_or_default();
            return Some(Event {
                petal_name: "candle".to_string(),
                event_name: "load".to_string(),
                model_name: Some("phi".to_string()),
                payload: Types::Message(repo),
            });
        }
        None
    }
}
