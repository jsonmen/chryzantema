pub mod phi;
pub use phi::Phi;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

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

pub fn hub_load_safetensors(
    repo: &hf_hub::api::sync::ApiRepo,
    json_file: &str,
) -> anyhow::Result<Vec<std::path::PathBuf>> {
    let json_path = repo.get(json_file).map_err(|e| anyhow::anyhow!(e))?;
    let file = std::fs::File::open(json_path)?;
    let json: serde_json::Value = serde_json::from_reader(&file).map_err(|e| anyhow::anyhow!(e))?;
    
    let weight_map = match json.get("weight_map") {
        None => return Err(anyhow::anyhow!("no weight map")),
        Some(serde_json::Value::Object(map)) => map,
        Some(_) => return Err(anyhow::anyhow!("weight map is not a map")),
    };
    
    let mut safetensors_files = std::collections::HashSet::new();
    for value in weight_map.values() {
        if let Some(file) = value.as_str() {
            safetensors_files.insert(file.to_string());
        }
    }
    
    let mut result = Vec::new();
    for v in safetensors_files {
        let path = repo.get(&v).map_err(|e| anyhow::anyhow!(e))?;
        result.push(path);
    }
    
    Ok(result)
}
