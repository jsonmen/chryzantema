mod petals;

use std::path::PathBuf;
use std::sync::Arc;

use chryzantema_config::{get_config, get_default_config_path};
use chryzantema_core::run_server;
use chryzantema_pm::initialize_system;
use chryzantema_types::Types;
use clap::{Arg, ArgAction, ArgMatches, Command};
use rustyline::DefaultEditor;
use rustyline::error::ReadlineError;
use serde_json::json;
use tracing_subscriber::{EnvFilter, fmt::format::FmtSpan};

use chryzantema_hdk::{Client, ReceivedEvent};

fn build_cli() -> Command {
    Command::new("chryzantema")
        .version("1.0")
        .author("jsonmen")
        .about("Chryzantema CLI & REPL")
        .arg(
            Arg::new("client_name")
                .long("client-name")
                .global(true)
                .default_value("cli")
                .help("Client name used for config lookup"),
        )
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
                .about("Send an event via Client")
                .arg(
                    Arg::new("petal_name")
                        .required(true)
                        .help("Name of the target petal"),
                )
                .arg(
                    Arg::new("event_name")
                        .required(true)
                        .help("Name of the event"),
                )
                .arg(
                    Arg::new("payload")
                        .required(false)
                        .help("Payload string, @role: msg, JSON, or error message"),
                )
                .arg(
                    Arg::new("type")
                        .short('t')
                        .long("type")
                        .default_value("auto")
                        .value_parser(["auto", "trigger", "success", "error"])
                        .help("Payload type for debugging: auto | trigger | success | error"),
                )
                .arg(
                    Arg::new("stream")
                        .short('s')
                        .long("stream")
                        .action(ArgAction::SetTrue)
                        .help("Print stream items one by one as they arrive instead of collecting into a Vec"),
                )
                .arg(
                    Arg::new("auto_approve")
                        .long("auto-approve")
                        .action(ArgAction::SetTrue)
                        .help("Automatically approve any approval prompts returned by the server"),
                ),
        )
}

fn parse_chat_prefix(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim();
    if !trimmed.starts_with('@') {
        return None;
    }

    let (role_part, msg_part) = trimmed[1..].split_once(':')?;
    let role = role_part.trim();

    if !role.is_empty() && !role.contains(char::is_whitespace) {
        Some((role.to_string(), msg_part.trim_start().to_string()))
    } else {
        None
    }
}

fn build_payload(payload_type: &str, payload_raw: Option<&str>) -> anyhow::Result<Types> {
    match payload_type {
        "trigger" => Ok(Types::Trigger),
        "success" => Ok(Types::Success),
        "error" => {
            let msg = payload_raw
                .unwrap_or("Debug error triggered from CLI")
                .to_string();
            Ok(Types::Error(msg))
        }
        "auto" | _ => {
            let raw = payload_raw.unwrap_or("");
            if raw.is_empty() {
                return Ok(Types::Trigger);
            }
            if let Some((role, msg)) = parse_chat_prefix(raw) {
                Ok(Types::Value(json!({ "role": role, "message": msg })))
            } else if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(raw) {
                Ok(Types::Value(json_val))
            } else {
                Ok(Types::Value(serde_json::Value::String(raw.to_string())))
            }
        }
    }
}

fn print_types_payload(label: &str, payload: &Types) -> anyhow::Result<()> {
    match payload {
        Types::Trigger => println!("  {label}: [Trigger]"),
        Types::Success => println!("  {label}: [Success]"),
        Types::Value(serde_json::Value::String(s)) => println!("  {label} (String): {s}"),
        Types::Value(value) => {
            println!("  {label} (Value):");
            println!("{}", serde_json::to_string_pretty(value)?);
        }
        Types::Error(err) => eprintln!("  {label} [Error]: {err}"),
    }
    Ok(())
}

async fn handle_send(sub_m: &ArgMatches, client: &Client) -> anyhow::Result<()> {
    let petal_name = sub_m.get_one::<String>("petal_name").unwrap().as_str();
    let event_name = sub_m.get_one::<String>("event_name").unwrap().as_str();
    let payload_type = sub_m.get_one::<String>("type").unwrap().as_str();
    let payload_raw = sub_m.get_one::<String>("payload").map(String::as_str);
    let stream_live = sub_m.get_flag("stream");
    let auto_approve = sub_m.get_flag("auto_approve");

    let payload = build_payload(payload_type, payload_raw)?;

    tracing::info!(
        petal = petal_name,
        event = event_name,
        payload_type = payload_type,
        stream_live = stream_live,
        "Sending event via Client"
    );

    let event_id = client.send_event(petal_name, event_name, payload).await?;
    tracing::debug!(event_id, "Event queued; awaiting response");

    println!("--- Request #{event_id} -> {petal_name}::{event_name} ---");

    loop {
        match client.receive_event(event_id).await? {
            ReceivedEvent::Regular(resp_payload) => {
                print_types_payload("Result", &resp_payload)?;
                break;
            }
            ReceivedEvent::Approval { id, message } => {
                println!("  [Approval Requested] id={id}: {message}");
                let approved = if auto_approve {
                    println!("  -> Auto-approving request #{id}");
                    true
                } else {
                    print!("  Approve? [y/N]: ");
                    use std::io::Write;
                    std::io::stdout().flush()?;
                    let mut answer = String::new();
                    std::io::stdin().read_line(&mut answer)?;
                    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
                };

                tracing::info!(approval_id = id, approved, "Sending approval decision");
                client.respond_approval(id, approved).await?;
            }
            ReceivedEvent::Stream(stream_id) => {
                if stream_live {
                    tracing::info!(stream_id, "Streaming items item-by-item");
                    let mut rx = client.collect_stream(stream_id).await?;
                    println!("  Stream #{stream_id} (live):");
                    let mut idx = 0usize;
                    while let Some(item) = rx.recv().await {
                        print_types_payload(&format!("Chunk[{idx}]"), &item)?;
                        idx += 1;
                    }
                    println!("  Stream #{stream_id} finished ({idx} chunks).");
                } else {
                    tracing::info!(stream_id, "Collecting stream items into Vec");
                    let items: Vec<Types> = client.collect_stream_vec(stream_id).await?;
                    println!("  Stream #{stream_id} ({} items):", items.len());
                    for (idx, item) in items.iter().enumerate() {
                        print_types_payload(&format!("Item[{idx}]"), item)?;
                    }
                }
                break;
            }
        }
    }

    println!("----------------------------------------------");
    Ok(())
}

async fn run_repl(client: &Client) -> anyhow::Result<()> {
    let mut rl = DefaultEditor::new()?;
    println!("Welcome to Chryzantema REPL.");
    println!("Examples:");
    println!("  send <petal> <event> --type trigger");
    println!("  send <petal> <event> --type success");
    println!("  send <petal> <event> --type error \"simulated failure\"");
    println!("  send <petal> <event> --stream \"@user: hello\"");
    println!("Type 'exit' or 'quit' to leave. (Tracing logs are emitted to stderr)");

    loop {
        match rl.readline("chryzantema > ") {
            Ok(line) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed == "exit" || trimmed == "quit" {
                    break;
                }

                let _ = rl.add_history_entry(trimmed);

                let mut args = match shell_words::split(trimmed) {
                    Ok(args) => args,
                    Err(_) => {
                        eprintln!("Error: Mismatched quotes in input.");
                        continue;
                    }
                };

                args.insert(0, "chryzantema".to_string());

                match build_cli().try_get_matches_from(args) {
                    Ok(matches) => match matches.subcommand() {
                        Some(("send", sub_m)) => {
                            if let Err(e) = handle_send(sub_m, client).await {
                                eprintln!("Command Error: {e}");
                            }
                        }
                        Some(("repl", _)) => {
                            println!("Already in REPL mode.");
                        }
                        _ => {
                            println!(
                                "Usage: send <petal> <event> [payload] [--type auto|trigger|success|error] [--stream]"
                            );
                        }
                    },
                    Err(e) => {
                        eprintln!("{e}");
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
                eprintln!("REPL Error: {err:?}");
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
            let client_name = matches.get_one::<String>("client_name").unwrap();
            let mut client = Client::new(client_name, config.client)?;
            client.connect(config.server.socket_path).await?;
            handle_send(sub_m, &client).await?;
            client.disconnect().await?;
        }
        Some(("repl", _)) => {
            let client_name = matches.get_one::<String>("client_name").unwrap();
            let mut client = Client::new(client_name, config.client)?;
            client.connect(config.server.socket_path).await?;
            run_repl(&client).await?;
            client.disconnect().await?;
        }
        _ => {
            tracing::info!("Chryzantema server running...");
            let pm = initialize_system(config_path).await?;
            let arc_pm = Arc::new(pm);
            Arc::clone(&arc_pm).register_pm_petal().await;
            run_server(config.server.socket_path, arc_pm).await?;
        }
    }

    Ok(())
}
