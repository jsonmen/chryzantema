mod model_meta;
mod models_config;
use async_trait::async_trait;
use chryzantema_sdk::{
    Event, Petal, PetalCli, PetalKind, SOCKET_PATH, Types, get_config_dir, receive_event,
    send_event,
};
use clap::{Args, Command, FromArgMatches};
use hf_hub::api::tokio::Api;
use model_meta::{ModelMeta, ModelStorage};
use models_config::ModelsConfig;
use std::path::PathBuf;
use tokio::net::UnixStream;
use tokio::runtime::Handle;

pub static MODELS_CONFIG_FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub fn get_models_config_file() -> PathBuf {
    MODELS_CONFIG_FILE
        .get_or_init(|| {
            let mut config_dir = get_config_dir();
            config_dir.push("models_config.json");
            config_dir
        })
        .clone()
}
#[derive(Default)]
pub struct Orchestrator {
    stream: Option<UnixStream>,
    model: Option<String>,
    backend: Option<String>,
    chat_mode: bool,
    chat: Vec<Types>,
}

#[async_trait]
impl Petal for Orchestrator {
    async fn handle_event(&mut self, event: Event) -> anyhow::Result<Types> {
        match event.payload {
            Types::ChatMessage { role, message } => match event.event_name.as_str() {
                "ask" => {
                    let mut stream = match self.stream.take() {
                        Some(s) => s,
                        None => UnixStream::connect(SOCKET_PATH).await?,
                    };
                    let (backend, model) = event
                        .model_name
                        .split_once(':')
                        .expect("Model name must contain a colon");

                    let model_name = match model {
                        "default" => self
                            .model
                            .clone()
                            .ok_or_else(|| anyhow::anyhow!("No model loaded"))?,
                        _ => model.to_string(),
                    };

                    let backend_name = match backend {
                        "default" => self
                            .backend
                            .clone()
                            .ok_or_else(|| anyhow::anyhow!("No default backend specified"))?,
                        _ => backend.to_string(),
                    };

                    let (mut reader, mut writer) = stream.split();
                    let event = Event {
                        petal_name: backend_name,
                        event_name: String::from("ask"),
                        model_name: model_name,
                        payload: Types::ChatMessage {
                            role: role.clone(),
                            message: message.clone(),
                        },
                    }
                    .into();

                    send_event(&mut writer, &event).await?;

                    let response_event = receive_event(&mut reader).await?;

                    if self.chat_mode {
                        self.chat.push(Types::ChatMessage { role, message });
                        self.chat.push(response_event.payload.clone());
                    }
                    Ok(response_event.payload)
                }
                _ => Ok(Types::ErrorMessage("Wrong event name".to_string())),
            },
            Types::Message(message) => match event.event_name.as_str() {
                "load_model" => {
                    let mut stream = match self.stream.take() {
                        Some(s) => s,
                        None => UnixStream::connect(SOCKET_PATH).await?,
                    };
                    let (model, backend) = event
                        .model_name
                        .split_once(':')
                        .expect("Model name must contain a colon");

                    let model_name = match model {
                        "default" => self
                            .model
                            .clone()
                            .ok_or_else(|| anyhow::anyhow!("No model loaded"))?,
                        _ => model.to_string(),
                    };

                    let backend_name = match backend {
                        "default" => self
                            .backend
                            .clone()
                            .ok_or_else(|| anyhow::anyhow!("No default backend specified"))?,
                        _ => backend.to_string(),
                    };

                    let (mut reader, mut writer) = stream.split();
                    let event = Event {
                        petal_name: backend_name,
                        event_name: String::from("load"),
                        model_name: model_name,
                        payload: Types::Message(message),
                    }
                    .into();

                    send_event(&mut writer, &event).await?;
                    let response_event = receive_event(&mut reader).await?;

                    Ok(response_event.payload)
                }
                "create_failed" => Ok(Types::ErrorMessage(message)),
                "save_chat" => Ok(Types::Message(message)),
                "load_chat" | "create_model" => Ok(Types::Message(message)),
                _ => Ok(Types::ErrorMessage("Wrong event name".to_string())),
            },
            _ => Ok(Types::ErrorMessage("Wrong data type".to_string())),
        }
    }

    fn supported_events(&self) -> Vec<String> {
        vec![
            "ask".to_string(),
            "save_chat".to_string(),
            "load_model".to_string(),
            "load_chat".to_string(),
            "create_chat".to_string(),
            "create_model".to_string(),
        ]
    }
    fn kind(&self) -> PetalKind {
        PetalKind::Ai
    }
}
#[derive(Default)]
pub struct OrchestratorCli;

impl PetalCli for OrchestratorCli {
    fn build_command(&self) -> Command {
        let mut create_local_model = clap::Command::new("local").arg(clap::Arg::new("path"));
        create_local_model = ModelMeta::augment_args(create_local_model);

        let mut create_hf_model = clap::Command::new("hf").args([
            clap::Arg::new("repo").required(true),
            clap::Arg::new("filename").required(true),
        ]);
        create_hf_model = ModelMeta::augment_args(create_hf_model);

        let mut create_api_model = clap::Command::new("api").arg(clap::Arg::new("url"));
        create_api_model = ModelMeta::augment_args(create_api_model);

        Command::new("orchestrator")
            .about("Manages the orchestration layer")
            .visible_alias("orch")
            .subcommands([
                clap::Command::new("ask").args([
                    clap::Arg::new("prompt").required(true).help("Prompt"),
                    clap::Arg::new("model").help("Name of the model to respond"),
                    clap::Arg::new("backend").help("Backend name on which model is live"),
                ]),
                clap::Command::new("load").subcommands([
                    clap::Command::new("model").args([
                        clap::Arg::new("model_name")
                            .required(true)
                            .help("Name of model which you want to load"),
                        clap::Arg::new("backend_name")
                            .required(true)
                            .help("Name of backend (petal) where model should be inferenced"),
                    ]),
                    clap::Command::new("chat").arg(
                        clap::Arg::new("chat_name")
                            .required(true)
                            .help("Name of chat which you want to load"),
                    ),
                ]),
                clap::Command::new("save").arg(
                    clap::Arg::new("chat_name")
                        .required(true)
                        .help("Chat name for saving"),
                ),
                clap::Command::new("create").subcommands([
                    clap::Command::new("chat"),
                    clap::Command::new("model")
                        .arg(
                            clap::Arg::new("model_name")
                                .required(true)
                                .help("Name of model which you want to create"),
                        )
                        .subcommands([create_local_model, create_hf_model, create_api_model]),
                ]),
            ])
    }

    fn handle_matches(&self, matches: &clap::ArgMatches) -> Option<Event> {
        if let Some(ask_matches) = matches.subcommand_matches("ask") {
            let prompt = ask_matches.get_one::<String>("prompt")?;

            let model_name = match ask_matches.get_one::<String>("model") {
                Some(name) => name.to_string(),
                None => String::from("default"),
            };
            let backend_name = match ask_matches.get_one::<String>("backend") {
                Some(name) => name.to_string(),
                None => String::from("default"),
            };

            return Some(
                Event {
                    petal_name: "orchestrator".to_string(),
                    event_name: "ask".to_string(),
                    model_name: format!("{}:{}", backend_name, model_name),
                    payload: Types::ChatMessage {
                        role: "user".to_string(),
                        message: prompt.to_string(),
                    },
                }
                .into(),
            );
        }

        if let Some(load_matches) = matches.subcommand_matches("load") {
            if let Some(chat_matches) = load_matches.subcommand_matches("chat") {
                let chat_name = chat_matches.get_one::<String>("chat_name")?;
                return Some(Event {
                    petal_name: "orchestrator".to_string(),
                    event_name: "load_chat".to_string(),
                    model_name: chat_name.to_string(),
                    payload: Types::Message(format!("Chat `{}` is successfully loaded", chat_name)),
                });
            }
            if let Some(model_matches) = load_matches.subcommand_matches("model") {
                let model_name = model_matches.get_one::<String>("model_name")?;
                let backend_name = model_matches.get_one::<String>("backend_name")?;
                return Some(Event {
                    petal_name: "orchestrator".to_string(),
                    event_name: "load_model".to_string(),
                    model_name: format!("{}:{}", backend_name, model_name),
                    payload: Types::Message(format!(
                        "Model `{}` is successfully loaded on {} backend",
                        model_name, backend_name
                    )),
                });
            }
        }

        if let Some(create_matches) = matches.subcommand_matches("create") {
            if let Some(_) = create_matches.subcommand_matches("chat") {
                return Some(Event {
                    petal_name: "orchestrator".to_string(),
                    event_name: "create_chat".to_string(),
                    model_name: "".to_string(),
                    payload: Types::Message(format!("Chat is successfully created")),
                });
            }

            if let Some(model_matches) = create_matches.subcommand_matches("model") {
                let model_name = model_matches.get_one::<String>("model_name")?;
                if let Some(local_matches) = model_matches.subcommand_matches("local") {
                    let path = local_matches.get_one::<String>("path")?;
                    let mut meta = ModelMeta::from_arg_matches(local_matches).ok()?;

                    let payload = Types::Message(format!(
                        "Model `{}` with path {} successfully created and can be inferenced on {} backend",
                        model_name, path, meta.backend
                    ));
                    meta.model_storage = ModelStorage::Local { path: path.into() };

                    let config_file = get_models_config_file();
                    ModelsConfig::load_push_and_save(model_name.clone(), meta, &config_file)
                        .ok()?;

                    return Some(Event {
                        petal_name: "orchestrator".to_string(),
                        event_name: "create_model".to_string(),
                        model_name: model_name.clone(),
                        payload,
                    });
                }
                if let Some(hf_matches) = model_matches.subcommand_matches("hf") {
                    let repo = hf_matches.get_one::<String>("repo")?;
                    let filename = hf_matches.get_one::<String>("filename")?;
                    let mut meta = ModelMeta::from_arg_matches(hf_matches).ok()?;

                    let handle = Handle::current();

                    let api = Api::new().ok()?;
                    let hf_repo = api.model(repo.to_string());

                    let download_result = tokio::task::block_in_place(|| {
                        handle.block_on(async { hf_repo.get(filename).await })
                    });
                    let path = match download_result {
                        Ok(path) => path,
                        Err(err) => {
                            return Some(Event {
                                petal_name: "llama-cpp".to_string(),
                                event_name: "create_failed".to_string(),
                                model_name: model_name.clone(),
                                payload: Types::Message(format!("HF Download failed: {err}")),
                            });
                        }
                    };
                    let payload = Types::Message(format!(
                        "Model `{}` with path {} successfully created and can be inferenced on {} backend",
                        model_name,
                        path.display(),
                        meta.backend
                    ));
                    meta.model_storage = ModelStorage::Local { path: path.clone() };

                    let config_file = get_models_config_file();
                    ModelsConfig::load_push_and_save(model_name.clone(), meta, &config_file)
                        .ok()?;

                    return Some(Event {
                        petal_name: "orchestrator".to_string(),
                        event_name: "create_model".to_string(),
                        model_name: model_name.clone(),
                        payload,
                    });
                }
                if let Some(_api_matches) = model_matches.subcommand_matches("api") {
                    todo!()
                }
            }
        }
        if let Some(save_matches) = matches.subcommand_matches("save") {
            let chat_name = save_matches.get_one::<String>("chat_name")?;
            return Some(Event {
                petal_name: "orchestrator".to_string(),
                event_name: "save_chat".to_string(),
                model_name: chat_name.to_string(),
                payload: Types::Message(format!("Chat `{}` is successfully loaded", chat_name)),
            });
        }
        None
    }
}
