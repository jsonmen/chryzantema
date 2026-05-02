use std::path::Path;
use std::collections::HashMap;
use crate::model_meta::ModelMeta;

pub struct ModelsConfig {
    pub models_config: HashMap<String, ModelMeta>,
}

impl ModelsConfig {
    pub fn new() -> Self {
        Self {
            models_config: HashMap::new()
        }
    }
    pub fn push(&mut self, model_name: String, model_meta: ModelMeta) -> anyhow::Result<()> {
        let mut i = 1;
        let mut in_session_name = model_name.clone();

        while self.models_config.contains_key(&in_session_name) {
            in_session_name = format!("{}--{}", &model_name, i);
            i += 1;
        }

        self.models_config.insert(in_session_name, model_meta).ok_or(anyhow::anyhow!("Model `{}` is already present in config", model_name))?;
        Ok(())
    }
    pub fn load(config_file: &Path) -> Self {
        let models_config: HashMap<String, ModelMeta> = if config_file.exists() {
            let data = std::fs::read_to_string(config_file).unwrap();
            serde_json::from_str(&data).unwrap_or_default()
        } else {
            HashMap::new()
        };
        Self {
            models_config
        }
    }
    pub fn save(&self, config_file: &Path) -> anyhow::Result<()> {
        let serialized = serde_json::to_string_pretty(&self.models_config)?;
        std::fs::write(config_file, serialized)?;
        Ok(())
    }
    pub fn load_push_and_save(model_name: String, model_meta: ModelMeta, config_file: &Path) -> anyhow::Result<()> {
        let mut conf = ModelsConfig::load(config_file);
        conf.push(model_name, model_meta)?;
        conf.save(config_file)?;

        Ok(())
    }
}
