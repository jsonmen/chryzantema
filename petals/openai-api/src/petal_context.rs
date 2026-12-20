use crate::OpenAiSession;
use arc_swap::ArcSwap;
use async_trait::async_trait;
use chryzantema_error::{ChryzantemaError, InferenceError};
use chryzantema_petal::PetalContext;
use chryzantema_proto::ResolvedConfig;
use dashmap::DashMap;
use reqwest::Client as HttpClient;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub struct OpenAiContext {
    pub http_client: HttpClient,
    pub config: Arc<OnceLock<ResolvedConfig>>,
    pub sessions: Arc<DashMap<String, Arc<OpenAiSession>>>,
    pub current_model_name: Arc<ArcSwap<Option<String>>>,
}

impl OpenAiContext {
    pub fn new() -> Result<Self, InferenceError> {
        let http_client = HttpClient::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| InferenceError::custom(format!("Failed to build reqwest client: {e}")))?;

        Ok(Self {
            http_client,
            config: Arc::new(OnceLock::new()),
            sessions: Arc::new(DashMap::new()),
            current_model_name: Arc::new(ArcSwap::from_pointee(None)),
        })
    }

    pub fn clone_config(&self) -> Option<ResolvedConfig> {
        self.config.get().cloned()
    }
}

#[async_trait]
impl PetalContext for OpenAiContext {
    async fn apply_config(
        &mut self,
        config: Option<ResolvedConfig>,
    ) -> Result<(), ChryzantemaError> {
        if let Some(cfg) = config {
            // One-time initialization; ignores if already set at startup.
            let _ = self.config.set(cfg);
        }
        Ok(())
    }
}
