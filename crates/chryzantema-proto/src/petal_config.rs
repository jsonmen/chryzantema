use chryzantema_error::PetalError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::collections::{HashMap, hash_map::Entry};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigValue {
    pub default_value: serde_json::Value,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PetalConfig {
    pub config_values: HashMap<String, ConfigValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedConfig {
    pub values: HashMap<String, serde_json::Value>,
}
impl ResolvedConfig {
    pub fn to_wasm_config(&self) -> BTreeMap<String, String> {
        self.values
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::to_string(v).unwrap_or_default()))
            .collect()
    }
}

impl PetalConfig {
    pub fn new() -> Self {
        Self {
            config_values: HashMap::new(),
        }
    }

    pub fn add_config_value<T: Into<serde_json::Value>>(
        &mut self,
        name: &str,
        description: &str,
        default_value: T,
    ) -> Result<(), PetalError> {
        let config_value = ConfigValue {
            default_value: default_value.into(),
            description: description.to_string(),
        };

        match self.config_values.entry(name.to_string()) {
            Entry::Occupied(_) => Err(PetalError::custom(format!(
                "Config value '{}' already exists",
                name
            ))),
            Entry::Vacant(entry) => {
                entry.insert(config_value);
                Ok(())
            }
        }
    }
    /// Just moves default values into ResolvedConfig
    pub fn to_resolved_config(self) -> ResolvedConfig {
        let values = self
            .config_values
            .into_iter()
            .map(|(k, v)| (k, v.default_value))
            .collect();
        ResolvedConfig { values }
    }
}

#[macro_export]
macro_rules! configuration {
    () => {
        None
    };
    ($( $name:expr => ($desc:expr, $val:expr) ),+ $(,)?) => {{
        let mut config = $crate::PetalConfig::new();
        $(
            config
                .add_config_value($name, $desc, $val)
                .expect("Duplicate config key during initialization");
        )+
        Some(config)
    }};
}
