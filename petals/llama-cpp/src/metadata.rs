use chryzantema_proto::{EventDescription, PetalMetadata, PropertyDescription};
use std::collections::HashMap;

fn chat_message_property() -> PropertyDescription {
    PropertyDescription {
        type_: "object".to_string(),
        description: Some("A single chat message.".to_string()),
        properties: Some({
            let mut msg_props = HashMap::new();
            msg_props.insert(
                "role".to_string(),
                PropertyDescription {
                    type_: "string".to_string(),
                    description: Some(
                        "Role of the message sender (e.g. \"user\", \"assistant\", \"system\")."
                            .to_string(),
                    ),
                    ..Default::default()
                },
            );
            msg_props.insert(
                "message".to_string(),
                PropertyDescription {
                    type_: "string".to_string(),
                    description: Some("Content of the message.".to_string()),
                    ..Default::default()
                },
            );
            msg_props
        }),
        required: Some(vec!["role".to_string(), "message".to_string()]),
        additional_properties: Some(false),
        ..Default::default()
    }
}

fn string_array_property(description: &str) -> PropertyDescription {
    PropertyDescription {
        type_: "array".to_string(),
        description: Some(description.to_string()),
        items: Some(Box::new(PropertyDescription {
            type_: "string".to_string(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn model_context_properties() -> HashMap<String, PropertyDescription> {
    let mut props = HashMap::new();
    props.insert(
        "system_prompt".to_string(),
        PropertyDescription {
            type_: "string".to_string(),
            description: Some("System prompt for the context.".to_string()),
            ..Default::default()
        },
    );
    props.insert(
        "tool_allowlist".to_string(),
        string_array_property("Optional list of allowed tool names for this context."),
    );
    props.insert(
        "tool_blocklist".to_string(),
        string_array_property("Optional list of blocked tool names for this context."),
    );
    props
}

fn tool_call_format_property() -> PropertyDescription {
    PropertyDescription {
        type_: "object".to_string(),
        description: Some(
            "Tool call parsing format. Accepts a preset string (e.g. \"qwenjson\", \"qwenxmlparams\", \"mistral\", \"deepseek\", \"genericjson\", \"python\", \"none\") or an object with kind/regex overrides."
                .to_string(),
        ),
        properties: Some({
            let mut tc_props = HashMap::new();
            tc_props.insert(
                "kind".to_string(),
                PropertyDescription {
                    type_: "string".to_string(),
                    description: Some("Tool call parser kind (default: \"None\").".to_string()),
                    enum_values: Some(vec![
                        "QwenJson".to_string(),
                        "QwenXmlParams".to_string(),
                        "Mistral".to_string(),
                        "DeepSeek".to_string(),
                        "GenericJson".to_string(),
                        "Python".to_string(),
                        "None".to_string(),
                    ]),
                    ..Default::default()
                },
            );
            tc_props.insert(
                "function_regex".to_string(),
                PropertyDescription {
                    type_: "string".to_string(),
                    description: Some(
                        "Optional envelope regex (group 1 = function name, optional group 2 = raw body)."
                            .to_string(),
                    ),
                    ..Default::default()
                },
            );
            tc_props.insert(
                "parameter_regex".to_string(),
                PropertyDescription {
                    type_: "string".to_string(),
                    description: Some(
                        "Optional XML-parameter regex (group 1 = key, group 2 = raw value)."
                            .to_string(),
                    ),
                    ..Default::default()
                },
            );
            tc_props
        }),
        additional_properties: Some(false),
        ..Default::default()
    }
}

fn llama_cpp_params_properties() -> HashMap<String, PropertyDescription> {
    let mut meta_props = HashMap::new();

    // Discriminator & path
    meta_props.insert(
        "type".to_string(),
        PropertyDescription {
            type_: "string".to_string(),
            description: Some("Must be \"LlamaCpp\".".to_string()),
            enum_values: Some(vec!["LlamaCpp".to_string()]),
            ..Default::default()
        },
    );
    meta_props.insert(
        "path".to_string(),
        PropertyDescription {
            type_: "string".to_string(),
            description: Some("Filesystem path to the GGUF model file.".to_string()),
            ..Default::default()
        },
    );

    // Core Sampling
    meta_props.insert(
        "temp".to_string(),
        PropertyDescription {
            type_: "number".to_string(),
            description: Some("Temperature (default: 0.80).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "top_p".to_string(),
        PropertyDescription {
            type_: "number".to_string(),
            description: Some("Top-p / nucleus sampling (default: 0.95).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "top_k".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some("Top-k sampling (default: 40).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "min_p".to_string(),
        PropertyDescription {
            type_: "number".to_string(),
            description: Some("Min-p sampling (default: 0.05).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "xtc_threshold".to_string(),
        PropertyDescription {
            type_: "number".to_string(),
            description: Some("XTC threshold (default: 0.10).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "xtc_probability".to_string(),
        PropertyDescription {
            type_: "number".to_string(),
            description: Some("XTC probability (default: 0.00).".to_string()),
            ..Default::default()
        },
    );

    // Penalties
    meta_props.insert(
        "presence_penalty".to_string(),
        PropertyDescription {
            type_: "number".to_string(),
            description: Some("Presence penalty (default: 0.00).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "frequency_penalty".to_string(),
        PropertyDescription {
            type_: "number".to_string(),
            description: Some("Frequency penalty (default: 0.00).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "repeat_penalty".to_string(),
        PropertyDescription {
            type_: "number".to_string(),
            description: Some("Repeat penalty (default: 1.00).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "repeat_last_n".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some("Repeat last N tokens (default: 64).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "dry_multiplier".to_string(),
        PropertyDescription {
            type_: "number".to_string(),
            description: Some("DRY multiplier (default: 0.00).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "dry_base".to_string(),
        PropertyDescription {
            type_: "number".to_string(),
            description: Some("DRY base (default: 1.75).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "dry_allowed_length".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some("DRY allowed length (default: 2).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "micro_stat".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some("Micro-stat (default: 0).".to_string()),
            ..Default::default()
        },
    );

    // Constraints, Generation Limits & Tool Calling
    meta_props.insert(
        "max_predict".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some(
                "Maximum number of tokens to predict. -1 = unlimited (default: -1).".to_string(),
            ),
            ..Default::default()
        },
    );
    meta_props.insert(
        "stop_strings".to_string(),
        string_array_property("List of stop strings."),
    );
    meta_props.insert(
        "seed".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some("RNG seed. -1 = random (default: -1).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "ignore_eos".to_string(),
        PropertyDescription {
            type_: "boolean".to_string(),
            description: Some("Ignore end-of-sequence token (default: false).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "grammar".to_string(),
        PropertyDescription {
            type_: "string".to_string(),
            description: Some("Optional GBNF grammar string.".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "chat_template".to_string(),
        PropertyDescription {
            type_: "string".to_string(),
            description: Some("Chat template name or content (default: \"chatml\").".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert("tool_call".to_string(), tool_call_format_property());
    meta_props.insert(
        "tool_allowlist".to_string(),
        string_array_property("Optional list of allowed tool names."),
    );
    meta_props.insert(
        "tool_blocklist".to_string(),
        string_array_property("Optional list of blocked tool names."),
    );

    // Local Hardware & Performance
    meta_props.insert(
        "context_size".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some("Context window size in tokens (default: 2048).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "flash_attn".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some(
                "Flash-attention policy. -1 = auto / disabled (default: -1).".to_string(),
            ),
            ..Default::default()
        },
    );
    meta_props.insert(
        "main_gpu_index".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some("Main GPU index (default: 0).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "number_of_cpu_threads".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some("Number of CPU threads (default: 4).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "batch_size".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some("Logical batch size (default: 2048).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "physical_batch_size".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some("Physical / µ-batch size (default: 512).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "mlock".to_string(),
        PropertyDescription {
            type_: "boolean".to_string(),
            description: Some("Lock model in RAM with mlock (default: false).".to_string()),
            ..Default::default()
        },
    );
    meta_props.insert(
        "n_gpu_layers".to_string(),
        PropertyDescription {
            type_: "integer".to_string(),
            description: Some(
                "Number of layers to offload to GPU. -1 = all (default: -1).".to_string(),
            ),
            ..Default::default()
        },
    );
    meta_props.insert(
        "cache_type_k".to_string(),
        PropertyDescription {
            type_: "string".to_string(),
            description: Some("KV cache type for keys (default: \"f16\").".to_string()),
            ..Default::default()
        },
    );

    meta_props
}

pub fn metadata() -> PetalMetadata {
    PetalMetadata {
        name: "llama-cpp".to_string(),
        events: {
            let mut events = HashMap::new();

            // --- ask ---
            events.insert(
                "ask".to_string(),
                EventDescription {
                    description:
                        "Send a message to the active context of the currently active model session and return the response text."
                            .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "role".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some(
                                    "Role of the message sender (e.g. \"user\", \"assistant\", \"system\")."
                                        .to_string(),
                                ),
                                ..Default::default()
                            },
                        );
                        props.insert(
                            "message".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Content of the message.".to_string()),
                                ..Default::default()
                            },
                        );
                        props
                    },
                    required: vec!["role".to_string(), "message".to_string()],
                    additional_properties: false,
                },
            );

            // --- chat_load ---
            events.insert(
                "chat_load".to_string(),
                EventDescription {
                    description:
                        "Load chat metadata and history into the active model session (creating a context if none exists)."
                            .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "title".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Human-readable title of the chat.".to_string()),
                                ..Default::default()
                            },
                        );
                        props.insert(
                            "creation_date".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some(
                                    "Chat creation timestamp formatted as RFC 3339.".to_string(),
                                ),
                                ..Default::default()
                            },
                        );
                        props.insert(
                            "last_message_date".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some(
                                    "Timestamp of the last message formatted as RFC 3339."
                                        .to_string(),
                                ),
                                ..Default::default()
                            },
                        );
                        props.insert(
                            "messages".to_string(),
                            PropertyDescription {
                                type_: "array".to_string(),
                                description: Some("Ordered list of chat messages to load.".to_string()),
                                items: Some(Box::new(chat_message_property())),
                                ..Default::default()
                            },
                        );
                        props.insert(
                            "tool_allowlist".to_string(),
                            string_array_property(
                                "Optional list of allowed tool names for the context manager.",
                            ),
                        );
                        props.insert(
                            "tool_blocklist".to_string(),
                            string_array_property(
                                "Optional list of blocked tool names for the context manager.",
                            ),
                        );
                        props
                    },
                    required: vec![
                        "title".to_string(),
                        "creation_date".to_string(),
                        "last_message_date".to_string(),
                        "messages".to_string(),
                    ],
                    additional_properties: false,
                },
            );

            // --- context_list ---
            events.insert(
                "context_list".to_string(),
                EventDescription {
                    description: "List all context session names for the currently active model."
                        .to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            // --- context_active_get ---
            events.insert(
                "context_active_get".to_string(),
                EventDescription {
                    description:
                        "Return the active context session name for the currently active model, or null if none is set."
                            .to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            // --- chat_history_get ---
            events.insert(
                "chat_history_get".to_string(),
                EventDescription {
                    description:
                        "Return the message history of the active context for the currently active model."
                            .to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            // --- chat_history_clear ---
            events.insert(
                "chat_history_clear".to_string(),
                EventDescription {
                    description:
                        "Clear the message history of the active context for the currently active model."
                            .to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            // --- model_load ---
            events.insert(
                "model_load".to_string(),
                EventDescription {
                    description:
                        "Load a llama.cpp GGUF model, create a new session, and set it as active. Only ModelParameters::LlamaCpp is supported."
                            .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "model_name".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some(
                                    "Desired session name for the model (suffixed with --N if already in use)."
                                        .to_string(),
                                ),
                                ..Default::default()
                            },
                        );
                        props.insert(
                            "system_prompt".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some(
                                    "System prompt associated with the model metadata."
                                        .to_string(),
                                ),
                                ..Default::default()
                            },
                        );
                        props.insert(
                            "params".to_string(),
                            PropertyDescription {
                                type_: "object".to_string(),
                                description: Some(
                                    "Model parameters. Must be of type \"LlamaCpp\".".to_string(),
                                ),
                                properties: Some(llama_cpp_params_properties()),
                                required: Some(vec!["type".to_string(), "path".to_string()]),
                                additional_properties: Some(false),
                                ..Default::default()
                            },
                        );
                        props
                    },
                    required: vec![
                        "model_name".to_string(),
                        "system_prompt".to_string(),
                        "params".to_string(),
                    ],
                    additional_properties: false,
                },
            );

            // --- model_unload ---
            events.insert(
                "model_unload".to_string(),
                EventDescription {
                    description:
                        "Unload a loaded model session by name and fall back to another loaded session if it was active."
                            .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "model_name".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Name of the model session to unload.".to_string()),
                                ..Default::default()
                            },
                        );
                        props
                    },
                    required: vec!["model_name".to_string()],
                    additional_properties: false,
                },
            );

            // --- model_list ---
            events.insert(
                "model_list".to_string(),
                EventDescription {
                    description: "Return a list of all currently loaded model session names."
                        .to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            // --- model_switch ---
            events.insert(
                "model_switch".to_string(),
                EventDescription {
                    description:
                        "Switch the active model session to an already-loaded session by name."
                            .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "session_name".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some(
                                    "Name of the existing session to make active.".to_string(),
                                ),
                                ..Default::default()
                            },
                        );
                        props
                    },
                    required: vec!["session_name".to_string()],
                    additional_properties: false,
                },
            );

            // --- model_active_get ---
            events.insert(
                "model_active_get".to_string(),
                EventDescription {
                    description:
                        "Return the name of the currently active model session, or null if none is active."
                            .to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            // --- context_create ---
            events.insert(
                "context_create".to_string(),
                EventDescription {
                    description:
                        "Create a new context session in the active model and set it as active if none is currently selected."
                            .to_string(),
                    properties: model_context_properties(),
                    required: vec!["system_prompt".to_string()],
                    additional_properties: false,
                },
            );

            // --- context_create_and_switch ---
            events.insert(
                "context_create_and_switch".to_string(),
                EventDescription {
                    description:
                        "Create a new context session in the active model and immediately switch to it."
                            .to_string(),
                    properties: model_context_properties(),
                    required: vec!["system_prompt".to_string()],
                    additional_properties: false,
                },
            );

            // --- context_switch ---
            events.insert(
                "context_switch".to_string(),
                EventDescription {
                    description:
                        "Switch the active context session in the current model to the specified context name."
                            .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "context_name".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Name of the target context session.".to_string()),
                                ..Default::default()
                            },
                        );
                        props
                    },
                    required: vec!["context_name".to_string()],
                    additional_properties: false,
                },
            );

            // --- context_delete ---
            events.insert(
                "context_delete".to_string(),
                EventDescription {
                    description:
                        "Delete a context session from the active model, falling back to another context if it was active."
                            .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "context_name".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Name of the context session to delete.".to_string()),
                                ..Default::default()
                            },
                        );
                        props
                    },
                    required: vec!["context_name".to_string()],
                    additional_properties: false,
                },
            );

            // --- chat_mode_set ---
            events.insert(
                "chat_mode_set".to_string(),
                EventDescription {
                    description: "Enable or disable chat mode on the currently active model session."
                        .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "enabled".to_string(),
                            PropertyDescription {
                                type_: "boolean".to_string(),
                                description: Some(
                                    "Whether chat mode should be enabled (true) or disabled (false)."
                                        .to_string(),
                                ),
                                ..Default::default()
                            },
                        );
                        props
                    },
                    required: vec!["enabled".to_string()],
                    additional_properties: false,
                },
            );

            events
        },
    }
}
