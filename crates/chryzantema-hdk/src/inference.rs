use crate::client::{Client, ReceivedEvent};
use crate::utils::{
    call_petal_expect_success, call_petal_expect_value, decode_json_value, to_value_payload,
};
use async_trait::async_trait;
use chryzantema_error::ClientError;
use chryzantema_proto::{ChatMessage, ChatMetadata, ModelContext, ModelMetadata, Prompt};
use chryzantema_types::Types;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::time::Duration;

/// Response payload returned by `model_load` (registered session name).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelSessionLoadResult {
    pub session_name: String,
}

/// Optional execution controls for `ask_with_options`.
#[derive(Debug, Clone, Default)]
pub struct AskOptions {
    /// Automatically approve runtime approval requests when encountered.
    pub auto_approve: bool,
    /// Optional request timeout.
    pub timeout: Option<Duration>,
}

/// Extension trait for inference, chat, model session, and context session events
/// on [`Client`], targeting `self.config.default_inference`.
#[async_trait]
pub trait InferenceExt {
    // -------------------------------------------------------------------------
    // 3.1 Inference & Chat Events
    // -------------------------------------------------------------------------

    /// Runs inference for a `Prompt` against the active model and active context session.
    async fn ask(&self, prompt: Prompt) -> Result<String, ClientError>;

    /// Convenience helper to construct a `Prompt` and run inference.
    async fn ask_text(
        &self,
        role: impl Into<String> + Send,
        message: impl Into<String> + Send,
        stream: bool,
    ) -> Result<String, ClientError>;

    /// Runs inference with explicit approval and timeout handling.
    async fn ask_with_options(
        &self,
        prompt: Prompt,
        options: AskOptions,
    ) -> Result<String, ClientError>;

    /// Initializes conversation/tool context state and loads existing messages.
    async fn chat_load(&self, metadata: ChatMetadata) -> Result<(), ClientError>;

    /// Returns the `Vec<ChatMessage>` stored in the active context session.
    async fn chat_history_get(&self) -> Result<Vec<ChatMessage>, ClientError>;

    /// Returns the active context history decoded as a custom type `H`.
    async fn chat_history_get_as<H>(&self) -> Result<H, ClientError>
    where
        H: DeserializeOwned;

    /// Clears all messages from the active context session.
    async fn chat_history_clear(&self) -> Result<(), ClientError>;

    /// Toggles chat mode on or off for the active model session.
    async fn chat_mode_set(&self, enabled: bool) -> Result<(), ClientError>;

    // -------------------------------------------------------------------------
    // 3.2 Model Session Lifecycle Events
    // -------------------------------------------------------------------------

    /// Loads a model, creates an initial context session, registers it, and marks it active.
    async fn model_load(
        &self,
        metadata: ModelMetadata,
    ) -> Result<ModelSessionLoadResult, ClientError>;

    /// Unloads a loaded model session by its registered session name.
    async fn model_unload(&self, model_name: impl Into<String> + Send) -> Result<(), ClientError>;

    /// Lists all currently loaded model session names.
    async fn model_list(&self) -> Result<Vec<String>, ClientError>;

    /// Switches the active model session to an already-loaded session.
    async fn model_switch(&self, session_name: impl Into<String> + Send)
    -> Result<(), ClientError>;

    /// Returns the name of the currently active model session, or `None` if unset.
    async fn model_active_get(&self) -> Result<Option<String>, ClientError>;

    // -------------------------------------------------------------------------
    // 3.3 Context Session Management Events
    // -------------------------------------------------------------------------

    /// Creates a new isolated context session inside the active model session.
    async fn context_create(&self, context: ModelContext) -> Result<String, ClientError>;

    /// Creates a new context session and immediately sets it as the active context.
    async fn context_create_and_switch(&self, context: ModelContext)
    -> Result<String, ClientError>;

    /// Switches the active context session within the active model session.
    async fn context_switch(
        &self,
        target_ctx_name: impl Into<String> + Send,
    ) -> Result<(), ClientError>;

    /// Deletes a named context session from the active model session.
    async fn context_delete(
        &self,
        target_ctx_name: impl Into<String> + Send,
    ) -> Result<(), ClientError>;

    /// Lists all context session names in the active model session.
    async fn context_list(&self) -> Result<Vec<String>, ClientError>;

    /// Returns the name of the active context session, or `None` if empty/unset.
    async fn context_active_get(&self) -> Result<Option<String>, ClientError>;

    // -------------------------------------------------------------------------
    // Dev Kit Helpers
    // -------------------------------------------------------------------------

    /// Helper to build a `ModelContext` with optional tool allow/block lists.
    fn build_model_context(
        system_prompt: impl Into<String>,
        tool_allowlist: Option<Vec<String>>,
        tool_blocklist: Option<Vec<String>>,
    ) -> ModelContext {
        ModelContext {
            system_prompt: system_prompt.into(),
            tool_allowlist,
            tool_blocklist,
        }
    }

    /// Loads a model, toggles chat mode, and loads initial chat history.
    async fn bootstrap_chat_session(
        &self,
        model: ModelMetadata,
        chat: ChatMetadata,
        chat_mode: bool,
    ) -> Result<String, ClientError>;

    /// Appends a user turn, runs `ask`, and returns the assistant response string.
    async fn send_user_turn(
        &self,
        message: impl Into<String> + Send,
        stream: bool,
    ) -> Result<String, ClientError>;
}

#[async_trait]
impl InferenceExt for Client {
    async fn ask(&self, prompt: Prompt) -> Result<String, ClientError> {
        self.ask_with_options(prompt, AskOptions::default()).await
    }

    async fn ask_text(
        &self,
        role: impl Into<String> + Send,
        message: impl Into<String> + Send,
        stream: bool,
    ) -> Result<String, ClientError> {
        let prompt = Prompt {
            role: role.into(),
            message: message.into(),
            stream,
        };
        self.ask(prompt).await
    }

    async fn ask_with_options(
        &self,
        prompt: Prompt,
        options: AskOptions,
    ) -> Result<String, ClientError> {
        let payload = to_value_payload(&prompt)?;
        let event_id = self
            .send_event(&self.config.default_inference, "ask", payload)
            .await?;

        let response = loop {
            let received = match options.timeout {
                Some(dur) => match tokio::time::timeout(dur, self.receive_event(event_id)).await {
                    Ok(res) => res?,
                    Err(_) => return Err(ClientError::EventReceiveTimeout),
                },
                None => self.receive_event(event_id).await?,
            };

            match received {
                ReceivedEvent::Regular(types_val) => break types_val,
                ReceivedEvent::Approval { id, .. } if options.auto_approve => {
                    self.approve(id).await?;
                }
                ReceivedEvent::Approval { id, message } => {
                    return Err(ClientError::custom(&format!(
                        "Approval required for event {id}: {message}"
                    )));
                }
                ReceivedEvent::Stream(stream_id) => {
                    break self.convert_stream_to_regular(stream_id).await?;
                }
            }
        };

        decode_json_value::<String>(response, "Types::Value(String)")
    }

    async fn chat_load(&self, metadata: ChatMetadata) -> Result<(), ClientError> {
        let payload = to_value_payload(&metadata)?;
        call_petal_expect_success(self, &self.config.default_inference, "chat_load", payload).await
    }

    async fn chat_history_get(&self) -> Result<Vec<ChatMessage>, ClientError> {
        self.chat_history_get_as::<Vec<ChatMessage>>().await
    }

    async fn chat_history_get_as<H>(&self) -> Result<H, ClientError>
    where
        H: DeserializeOwned,
    {
        call_petal_expect_value::<H>(
            self,
            &self.config.default_inference,
            "chat_history_get",
            Types::Trigger,
            "Types::Value(Vec<ChatMessage>,
        )",
        )
        .await
    }

    async fn chat_history_clear(&self) -> Result<(), ClientError> {
        call_petal_expect_success(
            self,
            &self.config.default_inference,
            "chat_history_clear",
            Types::Trigger,
        )
        .await
    }

    async fn chat_mode_set(&self, enabled: bool) -> Result<(), ClientError> {
        let payload = Types::Value(serde_json::Value::Bool(enabled));
        call_petal_expect_success(
            self,
            &self.config.default_inference,
            "chat_mode_set",
            payload,
        )
        .await
    }

    async fn model_load(
        &self,
        metadata: ModelMetadata,
    ) -> Result<ModelSessionLoadResult, ClientError> {
        let payload = to_value_payload(&metadata)?;
        let session_name: String = call_petal_expect_value(
            self,
            &self.config.default_inference,
            "model_load",
            payload,
            "Types::Value(String)",
        )
        .await?;
        Ok(ModelSessionLoadResult { session_name })
    }

    async fn model_unload(&self, model_name: impl Into<String> + Send) -> Result<(), ClientError> {
        let payload = Types::Value(serde_json::Value::String(model_name.into()));
        call_petal_expect_success(
            self,
            &self.config.default_inference,
            "model_unload",
            payload,
        )
        .await
    }

    async fn model_list(&self) -> Result<Vec<String>, ClientError> {
        call_petal_expect_value::<Vec<String>>(
            self,
            &self.config.default_inference,
            "model_list",
            Types::Trigger,
            "Types::Value(Vec<String>,
        )",
        )
        .await
    }

    async fn model_switch(
        &self,
        session_name: impl Into<String> + Send,
    ) -> Result<(), ClientError> {
        let payload = Types::Value(serde_json::Value::String(session_name.into()));
        call_petal_expect_success(
            self,
            &self.config.default_inference,
            "model_switch",
            payload,
        )
        .await
    }

    async fn model_active_get(&self) -> Result<Option<String>, ClientError> {
        call_petal_expect_value::<Option<String>>(
            self,
            &self.config.default_inference,
            "model_active_get",
            Types::Trigger,
            "Types::Value(String | null,
        )",
        )
        .await
    }

    async fn context_create(&self, context: ModelContext) -> Result<String, ClientError> {
        let payload = to_value_payload(&context)?;
        call_petal_expect_value::<String>(
            self,
            &self.config.default_inference,
            "context_create",
            payload,
            "Types::Value(String,
        )",
        )
        .await
    }

    async fn context_create_and_switch(
        &self,
        context: ModelContext,
    ) -> Result<String, ClientError> {
        let payload = to_value_payload(&context)?;
        call_petal_expect_value::<String>(
            self,
            &self.config.default_inference,
            "context_create_and_switch",
            payload,
            "Types::Value(String,
        )",
        )
        .await
    }

    async fn context_switch(
        &self,
        target_ctx_name: impl Into<String> + Send,
    ) -> Result<(), ClientError> {
        let payload = Types::Value(serde_json::Value::String(target_ctx_name.into()));
        call_petal_expect_success(
            self,
            &self.config.default_inference,
            "context_switch",
            payload,
        )
        .await
    }

    async fn context_delete(
        &self,
        target_ctx_name: impl Into<String> + Send,
    ) -> Result<(), ClientError> {
        let payload = Types::Value(serde_json::Value::String(target_ctx_name.into()));
        call_petal_expect_success(
            self,
            &self.config.default_inference,
            "context_delete",
            payload,
        )
        .await
    }

    async fn context_list(&self) -> Result<Vec<String>, ClientError> {
        call_petal_expect_value::<Vec<String>>(
            self,
            &self.config.default_inference,
            "context_list",
            Types::Trigger,
            "Types::Value(Vec<String>,
        )",
        )
        .await
    }

    async fn context_active_get(&self) -> Result<Option<String>, ClientError> {
        call_petal_expect_value::<Option<String>>(
            self,
            &self.config.default_inference,
            "context_active_get",
            Types::Trigger,
            "Types::Value(String | null,
        )",
        )
        .await
    }

    async fn bootstrap_chat_session(
        &self,
        model: ModelMetadata,
        chat: ChatMetadata,
        chat_mode: bool,
    ) -> Result<String, ClientError> {
        let loaded = self.model_load(model).await?;
        self.chat_mode_set(chat_mode).await?;
        self.chat_load(chat).await?;
        Ok(loaded.session_name)
    }

    async fn send_user_turn(
        &self,
        message: impl Into<String> + Send,
        stream: bool,
    ) -> Result<String, ClientError> {
        self.ask_text("user", message, stream).await
    }
}
