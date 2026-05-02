use serde::{Serialize, Deserialize};
use std::path::PathBuf;
use clap::Args;

#[derive(Args, Serialize, Deserialize, Clone)]
pub struct ModelMeta {
    #[clap(skip)]
    pub model_storage: ModelStorage,
    #[arg(long)]
    pub backend: String, 
    #[arg(long)]
    pub system_prompt: Option<String>,    

    // Core Sampling Parameters    
    #[arg(long)]
    pub temp: Option<f32>,
    #[arg(long)]
    pub top_p: Option<f32>,
    
    // Extended Sampling 
    #[arg(long)]
    pub top_k: Option<usize>,
    #[arg(long)]
    pub min_p: Option<f32>,
    
    // Penalties
    #[arg(long)]
    pub presence_penalty: Option<f32>,     
    #[arg(long)]
    pub frequency_penalty: Option<f32>, 
    #[arg(long)]
    pub repeat_penalty: Option<f32>,
    #[arg(long)]
    pub repeat_last_n: Option<usize>,
    #[arg(long)]
    pub dry_multiplier: Option<f32>, 
    #[arg(long)]
    pub micro_stat: Option<usize>,    

    // Constraints
    #[arg(long)]
    pub max_predict: Option<i32>,          
    #[arg(long)]
    pub stop_strings: Option<Vec<String>>,
    #[arg(long)]
    pub seed: Option<i32>,
    
    // Local Specific
    #[arg(long)]
    pub context_size: Option<u32>,
    #[arg(long)]
    pub flash_attn: Option<i32>,
    #[arg(long)]
    pub main_gpu_index: Option<i32>,
    #[arg(long)]
    pub number_of_cpu_threads: Option<usize>,
    #[arg(long)]
    pub batch_size: Option<u32>,
    #[arg(long)]
    pub physical_batch_size: Option<u32>,
    #[arg(long)]
    pub mlock: Option<bool>,
    #[arg(long)]
    pub n_gpu_layers: Option<i32>,
    #[arg(long)]
    pub cache_type_k: Option<String>,
    #[arg(long)]
    pub grammar: Option<String>,
    #[arg(long)]
    pub ignore_eos: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone)]
pub enum ModelStorage {
    Local {path: PathBuf},
    Api {url: String},
}
impl Default for ModelStorage {
    fn default() -> Self {
        Self::Local {path: Default::default()}
    }
}
