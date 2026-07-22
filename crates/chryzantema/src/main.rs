use chryzantema_config::Settings;
use chryzantema_core::run_server;
use chryzantema_pm::initialize_system;
use chryzantema_sdk::{Event, Types, receive_event, send_event};
use clap::{Arg, ArgMatches, Command};
use rustyline::DefaultEditor;
use rustyline::error::ReadlineError;
use std::path::Path;
use std::sync::Arc;
use tokio::io::{ReadHalf, WriteHalf, split};
use tokio::net::UnixStream;

// Separate the command definition so we can reuse it inside the REPL
fn build_cli() -> Command {
    Command::new("chryzantema")
        .version("1.0")
        .author("jsonmen")
        .about("todo: add proper description")
        .subcommand(
            Command::new("repl").about("Enter interactive REPL mode to send multiple events"),
        )
        .subcommand(
            Command::new("send")
                .about("Send an event to the socket")
                .arg(
                    Arg::new("petal_name")
                        .required(true)
                        .help("Name of the petal"),
                )
                .arg(
                    Arg::new("event_name")
                        .required(true)
                        .help("Name of the event"),
                )
                .arg(
                    Arg::new("model_name")
                        .required(true)
                        .help("Name of the model"),
                )
                .arg(
                    Arg::new("payload")
                        .required(true)
                        .help("The payload string"),
                ),
        )
}

async fn handle_send(
    sub_m: &ArgMatches,
    writer: &mut WriteHalf<UnixStream>,
    reader: &mut ReadHalf<UnixStream>,
) -> anyhow::Result<()> {
    let petal_name = sub_m.get_one::<String>("petal_name").cloned().unwrap();
    let event_name = sub_m.get_one::<String>("event_name").cloned().unwrap();
    let model_name = sub_m.get_one::<String>("model_name").cloned().unwrap();
    let payload_raw = sub_m.get_one::<String>("payload").cloned().unwrap();

    // Auto-detect JSON and convert to Types::Custom
    let payload = if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&payload_raw) {
        Types::Custom(json_val)
    } else {
        Types::Message(payload_raw)
    };

    let event = Event {
        petal_name: petal_name.clone(),
        event_name,
        model_name,
        payload: payload,
    };

    send_event(writer, &event).await?;
    let response_event = receive_event(reader).await?;

    match response_event.payload {
        Types::Trigger => {
            println!("⚡ [Trigger] Received empty trigger from '{petal_name}'");
        }
        Types::Message(msg) => {
            println!("Message: {msg}");
        }
        Types::ChatMessage { role, message } => {
            println!("💬 [{role}]");
            println!("Message: {message}");
        }
        Types::Custom(value) => {
            println!("📦 [Custom Payload]:");
            let pretty_json = serde_json::to_string_pretty(&value)?;
            println!("{pretty_json}");
        }
        Types::ErrorMessage(err) => {
            eprintln!("❌ Error from '{petal_name}': {err}");
        }
    }

    Ok(())
}

async fn run_repl<P: AsRef<Path>>(socket_path: P) -> anyhow::Result<()> {
    // 1. Establish the persistent socket connection
    let stream = UnixStream::connect(socket_path).await?;
    let (mut reader, mut writer) = split(stream);

    // 2. Initialize rustyline editor for history and line editing
    let mut rl = DefaultEditor::new()?;
    println!("Welcome to Chryzantema REPL. Type 'exit' or 'help' to manage.");

    loop {
        // Read input with a prompt
        let readline = rl.readline("chryzantema > ");
        match readline {
            Ok(line) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed == "exit" || trimmed == "quit" {
                    break;
                }

                // Save line to command history
                let _ = rl.add_history_entry(trimmed);

                // Use shell_words to parse arguments properly (handles quotes/escapes)
                let mut args = match shell_words::split(trimmed) {
                    Ok(args) => args,
                    Err(_) => {
                        eprintln!("Error: Mismatched quotes in input.");
                        continue;
                    }
                };

                // Prepend an arbitrary binary name because clap expects arguments
                // to start with the executable path/name
                args.insert(0, "chryzantema".to_string());

                // Parse the input via our existing clap layout
                match build_cli().try_get_matches_from(args) {
                    Ok(matches) => match matches.subcommand() {
                        Some(("send", sub_m)) => {
                            if let Err(e) = handle_send(sub_m, &mut writer, &mut reader).await {
                                eprintln!("Network Error: {}", e);
                            }
                        }
                        Some(("repl", _)) => {
                            println!("Already in REPL mode.");
                        }
                        Some((_, _)) => unreachable!(),
                        None => {
                            println!(
                                "Please provide a subcommand (e.g., 'send [petal] [event] [model] [payload]')"
                            );
                        }
                    },
                    Err(e) => {
                        // This prints help messages/validation errors without crashing the process
                        eprintln!("{}", e);
                    }
                }
            }
            Err(ReadlineError::Interrupted) => {
                println!("Ctrl-C caught. Exiting.");
                break;
            }
            Err(ReadlineError::Eof) => {
                println!("Ctrl-D caught. Exiting.");
                break;
            }
            Err(err) => {
                eprintln!("REPL Error: {:?}", err);
                break;
            }
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let matches = build_cli().get_matches();
    let config = Settings::default();

    match matches.subcommand() {
        Some(("send", sub_m)) => {
            // One-off connection variant
            let stream = UnixStream::connect(config.socket_path).await?;
            let (mut reader, mut writer) = split(stream);
            handle_send(sub_m, &mut writer, &mut reader).await?;
        }
        Some(("repl", _)) => {
            // Persistent connection variant
            run_repl(config.socket_path).await?;
        }
        Some((_, _)) => unreachable!(),
        None => {
            let pm = initialize_system();
            run_server(config.socket_path, Arc::new(pm)).await?;
        }
    }

    Ok(())
}
