use chryzantema_proto::{EventDescription, PetalMetadata, PropertyDescription};
use std::collections::HashMap;

pub fn metadata() -> PetalMetadata {
    PetalMetadata {
        name: "llama-cpp".to_string(),
        events: {
            let mut events = HashMap::new();

            // --- ask ---
            events.insert(
            "ask".to_string(),
            EventDescription {
                description: "Send a chat message to the currently active model session and receive a response.".to_string(),
                properties: {
                    let mut props = HashMap::new();
                    props.insert(
                        "role".to_string(),
                        PropertyDescription {
                            type_: "string".to_string(),
                            description: Some("The role of the message sender (e.g. \"user\", \"assistant\", \"system\").".to_string()),
                            enum_values: None,
                            items: None,
                            properties: None,
                            required: None,
                            additional_properties: None,
                        },
                    );
                    props.insert(
                        "message".to_string(),
                        PropertyDescription {
                            type_: "string".to_string(),
                            description: Some("The content of the message.".to_string()),
                            enum_values: None,
                            items: None,
                            properties: None,
                            required: None,
                            additional_properties: None,
                        },
                    );
                    props
                },
                required: vec!["role".to_string(), "message".to_string()],
                additional_properties: false,
            },
        );

            // --- load_chat ---
            events.insert(
            "load_chat".to_string(),
            EventDescription {
                description: "Load a full chat history (title + list of messages) into the currently active model session.".to_string(),
                properties: {
                    let mut props = HashMap::new();
                    props.insert(
                        "title".to_string(),
                        PropertyDescription {
                            type_: "string".to_string(),
                            description: Some("Human-readable title of the chat.".to_string()),
                            enum_values: None,
                            items: None,
                            properties: None,
                            required: None,
                            additional_properties: None,
                        },
                    );
                    props.insert(
                        "messages".to_string(),
                        PropertyDescription {
                            type_: "array".to_string(),
                            description: Some("Ordered list of chat messages to load.".to_string()),
                            enum_values: None,
                            items: Some(Box::new(PropertyDescription {
                                type_: "object".to_string(),
                                description: Some("A single chat message.".to_string()),
                                enum_values: None,
                                items: None,
                                properties: Some({
                                    let mut msg_props = HashMap::new();
                                    msg_props.insert(
                                        "role".to_string(),
                                        PropertyDescription {
                                            type_: "string".to_string(),
                                            description: Some("Role of the message (user/assistant/system).".to_string()),
                                            enum_values: None,
                                            items: None,
                                            properties: None,
                                            required: None,
                                            additional_properties: None,
                                        },
                                    );
                                    msg_props.insert(
                                        "message".to_string(),
                                        PropertyDescription {
                                            type_: "string".to_string(),
                                            description: Some("Content of the message.".to_string()),
                                            enum_values: None,
                                            items: None,
                                            properties: None,
                                            required: None,
                                            additional_properties: None,
                                        },
                                    );
                                    msg_props
                                }),
                                required: Some(vec!["role".to_string(), "message".to_string()]),
                                additional_properties: Some(false),
                            })),
                            properties: None,
                            required: None,
                            additional_properties: None,
                        },
                    );
                    props
                },
                required: vec!["title".to_string(), "messages".to_string()],
                additional_properties: false,
            },
        );

            // --- load ---
            events.insert(
    "load".to_string(),
    EventDescription {
        description: "Load a llama.cpp model and create a new session. \
                      Accepts either a full ModelEntry or a wrapper { name, ...ModelEntry }. \
                      Only ModelMeta::LlamaCpp is supported by this petal.".to_string(),
        properties: {
            let mut props = HashMap::new();

            // Optional explicit session name (from LoadedModelPayload)
            props.insert(
                "name".to_string(),
                PropertyDescription {
                    type_: "string".to_string(),
                    description: Some(
                        "Optional explicit name for the session. \
                         If omitted, the name is derived from the model path stem.".to_string(),
                    ),
                    enum_values: None,
                    items: None,
                    properties: None,
                    required: None,
                    additional_properties: None,
                },
            );

            // Required system prompt
            props.insert(
                "system_prompt".to_string(),
                PropertyDescription {
                    type_: "string".to_string(),
                    description: Some("System prompt that will be used for this model session.".to_string()),
                    enum_values: None,
                    items: None,
                    properties: None,
                    required: None,
                    additional_properties: None,
                },
            );

            // meta (ModelMeta)
            props.insert(
                "meta".to_string(),
                PropertyDescription {
                    type_: "object".to_string(),
                    description: Some(
                        "Model metadata. Must be of type \"LlamaCpp\" for this petal.".to_string(),
                    ),
                    enum_values: None,
                    items: None,
                    properties: Some({
                        let mut meta_props = HashMap::new();

                        // Discriminator
                        meta_props.insert(
                            "type".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Must be \"LlamaCpp\".".to_string()),
                                enum_values: Some(vec!["LlamaCpp".to_string()]),
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );

                        // path
                        meta_props.insert(
                            "path".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Filesystem path to the GGUF model file.".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );

                        // ---- flattened LlamaParameters ----

                        // Core Sampling
                        meta_props.insert(
                            "temp".to_string(),
                            PropertyDescription {
                                type_: "number".to_string(),
                                description: Some("Temperature (default: 0.80).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "top_p".to_string(),
                            PropertyDescription {
                                type_: "number".to_string(),
                                description: Some("Top-p / nucleus sampling (default: 0.95).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "top_k".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some("Top-k sampling (default: 40).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "min_p".to_string(),
                            PropertyDescription {
                                type_: "number".to_string(),
                                description: Some("Min-p sampling (default: 0.05).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "xtc_threshold".to_string(),
                            PropertyDescription {
                                type_: "number".to_string(),
                                description: Some("XTC threshold (default: 0.10).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "xtc_probability".to_string(),
                            PropertyDescription {
                                type_: "number".to_string(),
                                description: Some("XTC probability (default: 0.00).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );

                        // Penalties
                        meta_props.insert(
                            "presence_penalty".to_string(),
                            PropertyDescription {
                                type_: "number".to_string(),
                                description: Some("Presence penalty (default: 0.00).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "frequency_penalty".to_string(),
                            PropertyDescription {
                                type_: "number".to_string(),
                                description: Some("Frequency penalty (default: 0.00).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "repeat_penalty".to_string(),
                            PropertyDescription {
                                type_: "number".to_string(),
                                description: Some("Repeat penalty (default: 1.00).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "repeat_last_n".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some("Repeat last N tokens (default: 64).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "dry_multiplier".to_string(),
                            PropertyDescription {
                                type_: "number".to_string(),
                                description: Some("DRY multiplier (default: 0.00).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "dry_base".to_string(),
                            PropertyDescription {
                                type_: "number".to_string(),
                                description: Some("DRY base (default: 1.75).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "dry_allowed_length".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some("DRY allowed length (default: 2).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "micro_stat".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some("Micro-stat (default: 0).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );

                        // Constraints & Generation Limits
                        meta_props.insert(
                            "max_predict".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some(
                                    "Maximum number of tokens to predict. -1 = unlimited (default: -1).".to_string(),
                                ),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "stop_strings".to_string(),
                            PropertyDescription {
                                type_: "array".to_string(),
                                description: Some("List of stop strings.".to_string()),
                                enum_values: None,
                                items: Some(Box::new(PropertyDescription {
                                    type_: "string".to_string(),
                                    description: None,
                                    enum_values: None,
                                    items: None,
                                    properties: None,
                                    required: None,
                                    additional_properties: None,
                                })),
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "seed".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some("RNG seed. -1 = random (default: -1).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "ignore_eos".to_string(),
                            PropertyDescription {
                                type_: "boolean".to_string(),
                                description: Some("Ignore end-of-sequence token (default: false).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "grammar".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Optional GBNF grammar string.".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "chat_template".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some(
                                    "Chat template name or content (default: \"chatml\").".to_string(),
                                ),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );

                        // Local Hardware & Performance
                        meta_props.insert(
                            "context_size".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some("Context window size in tokens (default: 2048).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "flash_attn".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some(
                                    "Flash-attention policy. -1 = auto / disabled (default: -1).".to_string(),
                                ),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "main_gpu_index".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some("Main GPU index (default: 0).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "number_of_cpu_threads".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some("Number of CPU threads (default: 4).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "batch_size".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some("Logical batch size (default: 2048).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "physical_batch_size".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some("Physical / µ-batch size (default: 512).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "mlock".to_string(),
                            PropertyDescription {
                                type_: "boolean".to_string(),
                                description: Some("Lock model in RAM with mlock (default: false).".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "n_gpu_layers".to_string(),
                            PropertyDescription {
                                type_: "integer".to_string(),
                                description: Some(
                                    "Number of layers to offload to GPU. -1 = all (default: -1).".to_string(),
                                ),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        meta_props.insert(
                            "cache_type_k".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some(
                                    "KV cache type for keys (default: \"f16\").".to_string(),
                                ),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );

                        meta_props
                    }),
                    required: Some(vec![
                        "type".to_string(),
                        "path".to_string(),
                    ]),
                    additional_properties: Some(false),
                },
            );

            props
        },
        required: vec!["system_prompt".to_string(), "meta".to_string()],
        additional_properties: false,
    },
);

            // --- unload ---
            events.insert(
                "unload".to_string(),
                EventDescription {
                    description: "Unload (remove) a previously loaded model session by name."
                        .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "model_name".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Name of the session to unload.".to_string()),
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        props
                    },
                    required: vec!["model_name".to_string()],
                    additional_properties: false,
                },
            );

            // --- get_sessions ---
            events.insert(
                "get_sessions".to_string(),
                EventDescription {
                    description: "Return a list of all currently loaded session names.".to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            // --- load_session ---
            events.insert(
                "load_session".to_string(),
                EventDescription {
                    description: "Switch the active session to an already-loaded session by name."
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
                                enum_values: None,
                                items: None,
                                properties: None,
                                required: None,
                                additional_properties: None,
                            },
                        );
                        props
                    },
                    required: vec!["session_name".to_string()],
                    additional_properties: false,
                },
            );

            // --- enable_chat_mode ---
            events.insert(
                "enable_chat_mode".to_string(),
                EventDescription {
                    description: "Enable chat mode on the currently active model session."
                        .to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            // --- disable_chat_mode ---
            events.insert(
                "disable_chat_mode".to_string(),
                EventDescription {
                    description: "Disable chat mode on the currently active model session."
                        .to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            events
        },
    }
}
