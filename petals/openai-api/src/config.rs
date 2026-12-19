use chryzantema_config::ClientConfig;
use chryzantema_proto::PetalConfig;

pub const CONTEXT_MANAGER_SETTING_KEY: &'static str = "context-manager";
pub fn config() -> Option<PetalConfig> {
    let mut config = PetalConfig::new();
    config
        .add_config_value(
            CONTEXT_MANAGER_SETTING_KEY,
            "Configuration for ContextManager tool calling client",
            // Should be safe because it's default value
            serde_json::to_value(ClientConfig::default()).unwrap(),
        )
        .ok()?;
    Some(config)
}
