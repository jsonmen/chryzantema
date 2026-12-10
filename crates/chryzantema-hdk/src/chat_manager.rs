use crate::client::Client;
use crate::inference::InferenceExt;
use crate::utils::{call_petal_expect_success, call_petal_expect_value, to_value_payload};
use async_trait::async_trait;
use chryzantema_error::ClientError;
use chryzantema_proto::{ChatEntry, ChatListItem, ChatMetadata};
use chryzantema_types::Types;

#[async_trait]
pub trait ChatManagerExt {
    /// Creates or updates a chat entry (`chat_id` + `ChatMetadata`).
    async fn create_chat(&self, entry: ChatEntry) -> Result<(), ClientError>;

    /// Removes a chat by `chat_id`.
    async fn remove_chat(&self, chat_id: impl Into<String> + Send) -> Result<(), ClientError>;

    /// Retrieves `ChatMetadata` for a chat by `chat_id`.
    async fn get_chat(
        &self,
        chat_id: impl Into<String> + Send,
    ) -> Result<ChatMetadata, ClientError>;

    /// Lists summary items (`chat_id` + `title`) for all stored chats.
    async fn list_chats(&self) -> Result<Vec<ChatListItem>, ClientError>;

    /// Fetches `ChatMetadata` by `chat_id` and loads it into the active inference context via `chat_load`.
    async fn get_and_load_chat(
        &self,
        chat_id: impl Into<String> + Send,
    ) -> Result<ChatMetadata, ClientError>
    where
        Self: InferenceExt + Sync;
}
#[async_trait]
impl ChatManagerExt for Client {
    async fn create_chat(&self, entry: ChatEntry) -> Result<(), ClientError> {
        let payload = to_value_payload(&entry)?;
        call_petal_expect_success(
            self,
            &self.config.chat_manager_petal,
            "create_chat",
            payload,
        )
        .await
    }

    async fn remove_chat(&self, chat_id: impl Into<String> + Send) -> Result<(), ClientError> {
        let payload = Types::Value(serde_json::Value::String(chat_id.into()));
        call_petal_expect_success(
            self,
            &self.config.chat_manager_petal,
            "remove_chat",
            payload,
        )
        .await
    }

    async fn get_chat(
        &self,
        chat_id: impl Into<String> + Send,
    ) -> Result<ChatMetadata, ClientError> {
        let payload = Types::Value(serde_json::Value::String(chat_id.into()));
        call_petal_expect_value::<ChatMetadata>(
            self,
            &self.config.chat_manager_petal,
            "get_chat",
            payload,
            "Types::Value(ChatMetadata)",
        )
        .await
    }

    async fn list_chats(&self) -> Result<Vec<ChatListItem>, ClientError> {
        call_petal_expect_value::<Vec<ChatListItem>>(
            self,
            &self.config.chat_manager_petal,
            "list_chats",
            Types::Trigger,
            "Types::Value(Vec<ChatListItem>)",
        )
        .await
    }

    async fn get_and_load_chat(
        &self,
        chat_id: impl Into<String> + Send,
    ) -> Result<ChatMetadata, ClientError>
    where
        Self: InferenceExt + Sync,
    {
        let meta = self.get_chat(chat_id).await?;
        self.chat_load(meta.clone()).await?;
        Ok(meta)
    }
}
