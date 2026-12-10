mod petals;
use chryzantema_config::{get_config, get_default_config_path};
use chryzantema_core::run_server;
use chryzantema_pm::initialize_system;
use chryzantema_proto::{Event, receive_event, send_event};
use chryzantema_types::Types;
use clap::{Arg, ArgMatches, Command};
use rustyline::DefaultEditor;
use rustyline::error::ReadlineError;
use serde_json::json;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{ReadHalf, WriteHalf, split};
use tokio::net::UnixStream;
use tracing_subscriber::{EnvFilter, fmt::format::FmtSpan};

// Separate the command definition so we can reuse it inside the REPL
fn build_cli() -> Command {
    Command::new("chryzantema")
        .version("1.0")
        .author("jsonmen")
        .about("todo: add proper description")
        .arg(
            Arg::new("config")
                .long("config")
                .global(true)
                .value_parser(clap::value_parser!(PathBuf))
                .help("Path to client configuration file"),
        )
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
                    Arg::new("payload")
                        .required(true)
                        .help("The payload string"),
                ),
        )
}
fn parse_chat_prefix(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim();
    if !trimmed.starts_with('@') {
        return None;
    }

    // Must match `@<role>: <message>` where role contains no spaces
    let (role_part, msg_part) = trimmed[1..].split_once(':')?;
    let role = role_part.trim();

    if !role.is_empty() && !role.contains(char::is_whitespace) {
        Some((role.to_string(), msg_part.trim_start().to_string()))
    } else {
        None
    }
}
async fn handle_send(
    sub_m: &ArgMatches,
    writer: &mut WriteHalf<UnixStream>,
    reader: &mut ReadHalf<UnixStream>,
) -> anyhow::Result<()> {
    let petal_name = sub_m.get_one::<String>("petal_name").cloned().unwrap();
    let event_name = sub_m.get_one::<String>("event_name").cloned().unwrap();
    let payload_raw = sub_m.get_one::<String>("payload").cloned().unwrap();

    // REPL Prefix Shortcut: `@user: message` or `@system: message`
    // `Types::ChatMessage { role, message }` was removed from the enum, so it
    // now travels as a `Types::Value` object with the same shape.
    let payload = if let Some((role, msg)) = parse_chat_prefix(&payload_raw) {
        Types::Value(json!({ "role": role, "message": msg }))
    }
    // Auto-detect JSON
    else if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&payload_raw) {
        Types::Value(json_val)
    }
    // Default plain message -> `Types::Message(String)` was removed; strings
    // now travel as `Types::Value(Value::String(_))`.
    else {
        Types::Value(serde_json::Value::String(payload_raw))
    };

    let event = Event {
        id: 0,
        petal_name: petal_name.clone(),
        event_name,
        is_special: false,
        payload,
    };

    send_event(writer, &event).await?;
    let response_event = receive_event(reader).await?;
    match response_event.payload {
        Types::Trigger => println!("⚡ [Trigger] Received empty trigger from '{petal_name}'"),
        Types::Success => println!("⚡ [Success] Received success from '{petal_name}'"),
        // `Message` and `ChatMessage` variants are gone. A plain string in
        // `Value` is printed as text (preserves the old `Message:` UX);
        // structured values are pretty-printed as before.
        Types::Value(serde_json::Value::String(s)) => println!("Message: {s}"),
        Types::Value(value) => {
            println!("📦 [Value Payload]:");
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
        Types::Error(err) => eprintln!("❌ Error from '{petal_name}': {err}"),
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
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .with_span_events(FmtSpan::NEW | FmtSpan::CLOSE)
        .init();
    let default_config_path = get_default_config_path()?;
    let matches = build_cli().get_matches();

    let config_path: PathBuf = matches
        .get_one::<PathBuf>("config")
        .cloned()
        .unwrap_or_else(|| default_config_path.clone());

    let config = get_config(config_path.clone(), "CHRYZANTEMA")?;

    match matches.subcommand() {
        Some(("send", sub_m)) => {
            let stream = UnixStream::connect(config.server.socket_path).await?;
            let (mut reader, mut writer) = split(stream);
            handle_send(sub_m, &mut writer, &mut reader).await?;
        }
        Some(("repl", _)) => {
            run_repl(config.server.socket_path).await?;
        }
        Some((_, _)) => unreachable!(),
        None => {
            tracing::info!("Chryzantema server running...");
            let pm = initialize_system(config_path).await?;
            let arc_pm = Arc::new(pm);
            Arc::clone(&arc_pm).register_pm_petal().await;
            run_server(config.server.socket_path, arc_pm).await?;
        }
    }

    Ok(())
}
