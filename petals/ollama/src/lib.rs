use chryzantema_sdk::{Event, PetalCli, PetalStruct, Types};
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

/// The developer's unique data state for Ollama
pub struct OllamaContext {
    pub client: Client,
    pub default_model: String,
}

impl OllamaContext {
    /// Sends a generation request to the local Ollama instance
    pub async fn get_response(&self, model: String, prompt: String) -> anyhow::Result<String> {
        let new_post = OllamaRequest {
            model,
            prompt,
            stream: false,
        };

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

/// Initializer configuring the PetalStruct with Ollama contextual states and routes
pub fn bootstrap_ollama() -> PetalStruct<OllamaContext> {
    // 1. Instantiate the explicit execution state
    let context = OllamaContext {
        client: Client::new(),
        default_model: "gemma3".to_string(),
    };

    // 2. Build the structural parent wrapper
    let mut plugin = PetalStruct::new("ollama", context);

    // 3. Register the event handler routes
    plugin.register_event("get_response", |payload, ctx| {
        let model = ctx.default_model.clone();

        // Capture context reference pointer explicitly for the async runtime block
        // Since ctx cannot be moved directly into the static future, we pull out the logic or clone the context reference strategy
        // To use methods on context, we can pass context components or wrap context in Arc if complex,
        // but here we can just execute the method by cloning or executing within the pinned block safely if we clone values or reference them.
        // Because get_response requires an active client reference, we extract what we need or clone the target client if cheap (Client uses Arc internally).
        let client = ctx.client.clone();

        Box::pin(async move {
            if let Types::ChatMessage { message, .. } = payload {
                // Reconstruct transient state inside the async move block
                let temp_ctx = OllamaContext {
                    client,
                    default_model: model.clone(),
                };
                match temp_ctx.get_response(model, message).await {
                    Ok(res) => Ok(Types::Message(res)),
                    Err(e) => Ok(Types::ErrorMessage(format!("Ollama API Error: {}", e))),
                }
            } else {
                Ok(Types::ErrorMessage(
                    "Invalid data payload type specified".to_string(),
                ))
            }
        })
    });

    plugin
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

    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<Event> {
        let prompt = matches.get_one::<String>("prompt")?;

        Some(Event {
            petal_name: "ollama".to_string(),

            event_name: "get_response".to_string(),

            model_name: "gemma3".to_string(),

            payload: Types::ChatMessage {
                role: "user".to_string(),

                message: prompt.clone(),
            },
        })
    }
}
