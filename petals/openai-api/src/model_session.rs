use crate::OpenAiContextSession;
use arc_swap::ArcSwap;
use chryzantema_proto::{OpenAiModelParameters, ToolSettings};
use dashmap::DashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct OpenAiSession {
    pub model_config: OpenAiModelParameters,
    pub default_system_prompt: String,
    pub default_tool_settings: ToolSettings,
    pub current_context_name: Arc<ArcSwap<String>>,
    pub contexts: DashMap<String, OpenAiContextSession>,
}

impl OpenAiSession {
    pub fn new(
        initial_context_name: impl Into<String>,
        model_config: OpenAiModelParameters,
        default_system_prompt: impl Into<String>,
        default_tool_settings: ToolSettings,
    ) -> Self {
        Self {
            model_config,
            default_system_prompt: default_system_prompt.into(),
            default_tool_settings,
            current_context_name: Arc::new(ArcSwap::from_pointee(initial_context_name.into())),
            contexts: DashMap::new(),
        }
    }

    pub fn generate_context_name() -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        format!("{:016x}", nanos as u64)
    }

    pub fn get_current_context_name(&self) -> String {
        (**self.current_context_name.load()).clone()
    }

    pub fn set_current_context_name(&self, name: impl Into<String>) {
        self.current_context_name.store(Arc::new(name.into()));
    }

    pub fn get_context_session(&self, name: &str) -> Option<OpenAiContextSession> {
        self.contexts.get(name).map(|entry| entry.value().clone())
    }

    pub fn set_chat_mode_all(&self, enabled: bool) {
        for entry in self.contexts.iter() {
            entry.value().set_chat_mode(enabled);
        }
    }
}
