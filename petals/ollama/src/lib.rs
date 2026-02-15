use async_trait::async_trait;
use chryzantema_sdk::{Event, Petal, PetalCli, Types};
use reqwest::Client;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct OllamaRequest {
    model: String,
    prompt: String,
    stream: bool,
}
#[derive(Deserialize)]
struct OllamaResponse {
    response: String,
}

pub struct Ollama {
    client: Client,
}
impl Ollama {
    pub fn new() -> Self {
        let client = Client::new();
        Self { client: client }
    }
    pub async fn get_response(&self, model: String, prompt: String) -> anyhow::Result<String> {
        let new_post = OllamaRequest {
            model,
            prompt,
            stream: false,
        };
        let response: OllamaResponse = self
            .client
            .post("http://localhost:11434/api/generate")
            .json(&new_post) // Serializes the struct to JSON
            .send()
            .await?
            .json()
            .await?;
        Ok(response.response)
    }
}

#[async_trait]
impl Petal for Ollama {
    async fn handle_event(&mut self, event: Event) -> anyhow::Result<Types> {
        match event.payload {
            Types::Message(message) => match event.event_name.as_str() {
                "get_response" => {
                    let response = self.get_response(String::from("gemma3"), message);
                    Ok(Types::Message(response.await?))
                }
                _ => Ok(Types::ErrorMessage("Wrong event name".to_string())),
            },
            _ => Ok(Types::ErrorMessage("Wrong data type".to_string())),
        }
    }
    fn supported_events(&self) -> Vec<String> {
        vec!["get_response".to_string()]
    }
}

pub struct OllamaCli;
impl OllamaCli {
    pub fn new() -> Self {
        Self {}
    }
}

impl PetalCli for OllamaCli {
    fn build_command(&self) -> clap::Command {
        clap::Command::new("ollama")
            .about("Interaction with Ollama")
            .arg(
                clap::Arg::new("prompt")
                    .required(true)
                    .help("Prompt for model"),
            )
    }

    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<Event> {
        let prompt = matches.get_one::<String>("prompt")?;
        Some(Event {
            petal_name: "ollama".to_string(),
            event_name: "get_response".to_string(),
            payload: Types::Message(prompt.clone()),
        })
    }
}
