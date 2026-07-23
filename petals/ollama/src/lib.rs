use chryzantema_proto::Event;
use chryzantema_sdk::{PetalStruct, PluginEntry, REGISTERED_PLUGINS, Types};
use chryzantema_traits::PetalCli;
use linkme::distributed_slice;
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

#[derive(Clone)]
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
    let context = OllamaContext {
        client: Client::new(),
        default_model: "gemma3".to_string(),
    };

    let mut plugin = PetalStruct::new("ollama", context);

    // Register the event handler routes
    plugin.register_event("get_response", |payload, ctx| {
        // Clone the entire context cleanly before entering the async block.
        // This satisfies the 'static lifetime enforcement of background thread loops.
        let ctx_clone = ctx.clone();

        Box::pin(async move {
            if let Types::ChatMessage { message, .. } = payload {
                let model = ctx_clone.default_model.clone();

                match ctx_clone.get_response(model, message).await {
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
            payload: Types::ChatMessage {
                role: "user".to_string(),
                message: prompt.clone(),
            },
        })
    }
}

#[distributed_slice(REGISTERED_PLUGINS)]
static OLLAMA_ENTRY: PluginEntry = PluginEntry {
    name: "ollama",
    create_petal: || Box::new(bootstrap_ollama()),
    create_cli: || Box::new(OllamaCli),
};
