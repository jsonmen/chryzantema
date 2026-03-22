pub mod phi;
pub use phi::Phi;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use minijinja::{context, Environment};
use serde::{Deserialize, Serialize};
use anyhow::{Result, Context};

#[async_trait::async_trait]
pub trait InferenceTextModel: Send {
    async fn load_model(&mut self, model_id: &str, device: Option<candle_core::Device>) -> anyhow::Result<()>;
    fn forward(&mut self, prompt: String) -> anyhow::Result<String>;
    fn eos_token_id(&self) -> u32;
    fn reset_cache(&mut self);
}

pub struct ModelManager {
    pub models: HashMap<String, Arc<Mutex<dyn InferenceTextModel>>>,
}

impl ModelManager {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Default for ModelManager {
    fn default() -> Self {
        let model_arc: Arc<Mutex<dyn InferenceTextModel>> = Arc::new(Mutex::new(Phi::new(true)));
        let mut models = HashMap::<String, Arc<Mutex<dyn InferenceTextModel>>>::new();
        models.insert("phi".to_string(), model_arc);
        Self { models }
    }
}
pub struct ModelMeta {
    pub repo: &'static str,
    pub revision: &'static str,
    pub model_file: &'static str,
    pub tokenizer_file: &'static str,
    pub chat_template: &'static str,
    pub config_file: Option<&'static str>,
    pub context_len: usize,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

pub fn apply_chat_template(
    meta: &ModelMeta,
    messages: Vec<ChatMessage>,
    add_generation_prompt: bool,
    eos_token: &str,
) -> Result<String> {
    let mut env = Environment::new();
    
    // We add the template to the environment
    // In production, you might want to cache this 'env' to avoid re-parsing
    env.add_template("chat", meta.chat_template)?;
    let template = env.get_template("chat")?;

    // Render the template with the provided context
    let rendered = template.render(context! {
        messages => messages,
        add_generation_prompt => add_generation_prompt,
        eos_token => eos_token,
    }).context("Failed to render chat template")?;

    Ok(rendered)
}
pub async fn hub_load_safetensors(
    repo: &hf_hub::api::tokio::ApiRepo, 
    json_file: &str,
) -> anyhow::Result<Vec<std::path::PathBuf>> {
    let json_path = repo.get(json_file).await?; 
    let file = std::fs::File::open(json_path)?;
    let json: serde_json::Value = serde_json::from_reader(&file)?;
    
    let weight_map = json.get("weight_map")
        .and_then(|v| v.as_object())
        .ok_or_else(|| anyhow::anyhow!("no valid weight map found"))?;
    
    let mut safetensors_files = std::collections::HashSet::new();
    for value in weight_map.values() {
        if let Some(file) = value.as_str() {
            safetensors_files.insert(file.to_string());
        }
    }
    
    let mut result = Vec::new();
    for v in safetensors_files {
        // Note the .await here as well
        let path = repo.get(&v).await?; 
        result.push(path);
    }
    
    Ok(result)
}
