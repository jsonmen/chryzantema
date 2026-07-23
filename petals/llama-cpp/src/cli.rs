use chryzantema_proto::Event;
use chryzantema_traits::PetalCli;
use chryzantema_types::Types;
use clap::{Arg, Command};

#[derive(Default)]
pub struct LlamaCppCli;

impl PetalCli for LlamaCppCli {
    fn build_command(&self) -> Command {
        Command::new("llama-cpp")
            .about("Interaction with llama.cpp")
            .subcommands([
                Command::new("load").arg(
                    Arg::new("model_name")
                        .required(true)
                        .help("Name of the model registered in model_manager"),
                ),
                Command::new("unload").arg(
                    Arg::new("model_name")
                        .required(true)
                        .help("Name of the model session to unload"),
                ),
                Command::new("ask").args([
                    Arg::new("prompt").required(true).help("Prompt text"),
                    Arg::new("model").help("Target model session name (optional)"),
                ]),
                Command::new("list").about("List active loaded model sessions"),
            ])
    }

    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<Event> {
        if let Some(load_matches) = matches.subcommand_matches("load") {
            let model_name = load_matches.get_one::<String>("model_name")?;
            return Some(Event {
                petal_name: "llama-cpp".to_string(),
                event_name: "load".to_string(),
                payload: Types::Message(model_name.clone()),
            });
        }

        if let Some(unload_matches) = matches.subcommand_matches("unload") {
            let model_name = unload_matches.get_one::<String>("model_name")?;
            return Some(Event {
                petal_name: "llama-cpp".to_string(),
                event_name: "unload".to_string(),
                payload: Types::Message(model_name.clone()),
            });
        }

        if let Some(ask_matches) = matches.subcommand_matches("ask") {
            let prompt = ask_matches.get_one::<String>("prompt")?;
            return Some(Event {
                petal_name: "llama-cpp".to_string(),
                event_name: "ask".to_string(),
                payload: Types::ChatMessage {
                    role: "user".to_string(),
                    message: prompt.to_string(),
                },
            });
        }

        if matches.subcommand_matches("list").is_some() {
            return Some(Event {
                petal_name: "llama-cpp".to_string(),
                event_name: "get_models".to_string(),
                payload: Types::Message(String::new()),
            });
        }

        None
    }
}
