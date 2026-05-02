use async_trait::async_trait;
use chryzantema_sdk::{LlmEvent, EventKind, Petal, PetalCli, Types, PetalKind};
use reqwest::Client;
use serde::{Deserialize, Serialize};

/// Internal request structure for the Ollama API
#[derive(Serialize)]
struct OllamaRequest {
    model: String,
    prompt: String,
    stream: bool,
}

/// Internal response structure from the Ollama API
#[derive(Deserialize)]
struct OllamaResponse {
    response: String,
}

/// The backend worker for Ollama integration
#[derive(Default)]
pub struct Ollama {
    client: Client,
}

impl Ollama {
    /// Sends a generation request to the local Ollama instance
    pub async fn get_response(&self, model: String, prompt: String) -> anyhow::Result<String> {
        let new_post = OllamaRequest {
            model,
            prompt,
            stream: false,
        };

        // Standard HTTP POST to Ollama's local generation endpoint
        let response: OllamaResponse = self
            .client
            .post("http://localhost:11434/api/generate")
            .json(&new_post)
            .send()
            .await?
            .json()
            .await?;

        Ok(response.response)
    }
}

#[async_trait]
impl Petal for Ollama {
    /// Routes incoming system events to specific Ollama logic
    async fn handle_event(&mut self, event: EventKind) -> anyhow::Result<Types> {
        match event {
            EventKind::AiEvent(ai_event) => {
                match ai_event.payload {
                    Types::ChatMessage {role: _, message} => match ai_event.event_name.as_str() {
                        // Here is your multi-event routing logic
                        "get_response" => {
                            // Currently hardcoded to gemma3 - good for testing
                            let response = self.get_response(String::from("gemma3"), message);
                            Ok(Types::Message(response.await?))
                        }
                        _ => Ok(Types::ErrorMessage("Wrong event name".to_string())),
                    },
                    _ => Ok(Types::ErrorMessage("Wrong data type".to_string())),
                }
            }
            _ => Ok(Types::ErrorMessage("Wrong event type".to_string())),

        }
    }

    fn supported_events(&self) -> Vec<String> {
        vec!["get_response".to_string()]
    }
    fn kind(&self) -> PetalKind {
        PetalKind::Ai
    }
}

/// The CLI definition for the Ollama petal
#[derive(Default)]
pub struct OllamaCli;

impl PetalCli for OllamaCli {
    /// Defines the 'ollama' subcommand for the main CLI
    fn build_command(&self) -> clap::Command {
        clap::Command::new("ollama")
            .about("Interaction with Ollama")
            .arg(
                clap::Arg::new("prompt")
                    .required(true)
                    .help("The prompt to send to the model"),
            )
    }

    /// Converts the user's CLI input into a system-wide Event
    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<EventKind> {
        let prompt = matches.get_one::<String>("prompt")?;
        Some(LlmEvent {
            petal_name: "ollama".to_string(),
            event_name: "get_response".to_string(),
            model_name: "gemma3".to_string(),
            payload: Types::ChatMessage { role: "user".to_string(), message: prompt.clone()},
        }.into())
    }
}
