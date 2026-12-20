use crate::client::Client;
use crate::inference::InferenceExt;
use crate::utils::{call_petal_expect_success, call_petal_expect_value, to_value_payload};
use async_trait::async_trait;
use chryzantema_error::ClientError;
use chryzantema_proto::{ModelMetadata, ModelParameters, ToolSettings};
use chryzantema_types::Types;

/// Extension trait for the `model-manager` petal (`add_model`, `remove_model`, `get_model`, `list_models`)
/// plus helpers to fetch a stored model and load it into the inference runtime.
#[async_trait]
pub trait ModelManagerExt {
    /// Registers a new model (downloading HuggingFace weights on the host if needed).
    async fn add_model(&self, metadata: ModelMetadata) -> Result<(), ClientError>;

    /// Removes a model by name from the model registry.
    async fn remove_model(&self, model_name: impl Into<String> + Send) -> Result<(), ClientError>;

    /// Retrieves full `ModelMetadata` for a registered model by name.
    async fn get_model(
        &self,
        model_name: impl Into<String> + Send,
    ) -> Result<ModelMetadata, ClientError>;

    /// Lists all registered model names.
    async fn list_models(&self) -> Result<Vec<String>, ClientError>;

    /// Fetches a model by name from `model-manager` and loads it into the inference runtime.
    async fn get_and_load_model(
        &self,
        model_name: impl Into<String> + Send,
    ) -> Result<String, ClientError>
    where
        Self: InferenceExt + Sync;

    /// Helper to construct a `ModelMetadata` backed by `ModelParameters::LlamaCpp`.
    fn llama_cpp_model_metadata(
        model_name: impl Into<String>,
        system_prompt: impl Into<String>,
        path: impl Into<String>,
        params: chryzantema_proto::LlamaParameters,
        default_tool_settings: ToolSettings,
    ) -> ModelMetadata {
        ModelMetadata {
            model_name: model_name.into(),
            system_prompt: system_prompt.into(),
            params: ModelParameters::LlamaCpp {
                path: path.into(),
                params,
                tool_settings: default_tool_settings,
            },
        }
    }
}

#[async_trait]
impl ModelManagerExt for Client {
    async fn add_model(&self, metadata: ModelMetadata) -> Result<(), ClientError> {
        let payload = to_value_payload(&metadata)?;
        call_petal_expect_success(self, &self.config.model_manager_petal, "add_model", payload)
            .await
    }

    async fn remove_model(&self, model_name: impl Into<String> + Send) -> Result<(), ClientError> {
        let payload = Types::Value(serde_json::Value::String(model_name.into()));
        call_petal_expect_success(
            self,
            &self.config.model_manager_petal,
            "remove_model",
            payload,
        )
        .await
    }

    async fn get_model(
        &self,
        model_name: impl Into<String> + Send,
    ) -> Result<ModelMetadata, ClientError> {
        let payload = Types::Value(serde_json::Value::String(model_name.into()));
        call_petal_expect_value::<ModelMetadata>(
            self,
            &self.config.model_manager_petal,
            "get_model",
            payload,
            "Types::Value(ModelMetadata)",
        )
        .await
    }

    async fn list_models(&self) -> Result<Vec<String>, ClientError> {
        call_petal_expect_value::<Vec<String>>(
            self,
            &self.config.model_manager_petal,
            "list_models",
            Types::Trigger,
            "Types::Value(Vec<String>)",
        )
        .await
    }

    async fn get_and_load_model(
        &self,
        model_name: impl Into<String> + Send,
    ) -> Result<String, ClientError>
    where
        Self: InferenceExt + Sync,
    {
        let meta = self.get_model(model_name).await?;
        self.model_load(meta).await
    }
}
