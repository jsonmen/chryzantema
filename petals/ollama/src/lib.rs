use chryzantema_sdk::{Petal, Types};
use serde::{Serialize, Deserialize};
use reqwest::Client;
use async_trait::async_trait;
use anyhow::{self, Result};

#[derive(Serialize)]
struct OllamaRequest {
    model: String,
    prompt: String,
    stream: bool,
}
#[derive(Deserialize)]
struct OllamaResponse {
    response: String, // We only care about the "id" key
}
pub struct Ollama;
impl Ollama {
    pub fn new() -> Self {
        Self{}
    }
}

#[async_trait]
impl Petal for Ollama {
    async fn handle_event(&mut self, m: Types) -> anyhow::Result<Types> { 
        let client = Client::new();
        match m {
            Types::Message(message) => {
                let new_post = OllamaRequest {
                    model: String::from("gemma3"),
                    prompt: message,
                    stream: false,
                };
                let response: OllamaResponse = client.post("http://localhost:11434/api/generate")
                    .json(&new_post) // Serializes the struct to JSON
                    .send()
                    .await?
                    .json()
                    .await?;
                
                Ok(Types::Message(response.response))
            },
            _ => Ok(Types::Message("No response".to_string()))
        }

    }
}
