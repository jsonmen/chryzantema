use chryzantema_proto::CONFIG_FILENAME;
use serde::{Deserizalize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigValue {
    default_value: config::Value,
    description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PetalConfig {
    pub config_values: HashMap<String, ConfigValue>,
}

impl PetalConfig {
    pub fn new() -> Self {
        Self {
            config_values: HashMap::new(),
        }
    }

    pub fn add_config_value<T: Into<config::ValueKind>>(
        &mut self,
        name: &str,
        description: &str,
        default_value: T,
    ) -> anyhow::Result<()> {
        let config_value = ConfigValue {
            default_value: config::Value::new(Some(CONFIG_FILENAME), default_value),
            description: description.to_string(),
        };

        match self.config_values.entry(name.to_string()) {
            Entry::Occupied(_) => Err(anyhow::anyhow!(
                "Value with that name already exists in config values"
            )),
            Entry::Vacant(entry) => {
                entry.insert(config_value);
                Ok(())
            }
        }
    }
}

#[macro_export]
macro_rules! config {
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
