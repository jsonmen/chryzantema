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

pub fn metadata() -> PetalMetadata {
    PetalMetadata {
        name: "openai".to_string(),
        events: {
            let mut events = HashMap::new();

            // --- 1. ask ---
            events.insert(
                "ask".to_string(),
                EventDescription {
                    description:
                        "Send a message to the active context session of the currently active model and return the response text."
                            .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "role".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some(
                                    "The role of the message sender (e.g. \"user\", \"assistant\", \"system\")."
                                        .to_string(),
                                ),
                                ..Default::default()
                            },
                        );
                        props.insert(
                            "message".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("The content of the message.".to_string()),
                                ..Default::default()
                            },
                        );
                        props
                    },
                    required: vec!["role".to_string(), "message".to_string()],
                    additional_properties: false,
                },
            );

            // --- 2. chat_load ---
            events.insert(
                "chat_load".to_string(),
                EventDescription {
                    description:
                        "Load chat metadata and message history into the active model's context session (or create one if none is active)."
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

            // --- 3. chat_history_get ---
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

            // --- 4. chat_history_clear ---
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

            // --- 5. chat_mode_set ---
            events.insert(
                "chat_mode_set".to_string(),
                EventDescription {
                    description:
                        "Enable or disable chat mode across all contexts of the currently active model session."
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

            // --- 6. model_load ---
            events.insert(
                "model_load".to_string(),
                EventDescription {
                    description:
                        "Load an OpenAI API model session, verify API key availability, and set it as the active model. Only ModelParameters::OpenAiApi is supported."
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
                                    "Model parameters. Must use type \"OpenAiApi\".".to_string(),
                                ),
                                properties: Some({
                                    let mut p = HashMap::new();
                                    p.insert(
                                        "type".to_string(),
                                        PropertyDescription {
                                            type_: "string".to_string(),
                                            description: Some("Must be \"OpenAiApi\".".to_string()),
                                            enum_values: Some(vec!["OpenAiApi".to_string()]),
                                            ..Default::default()
                                        },
                                    );
                                    p.insert(
                                        "model".to_string(),
                                        PropertyDescription {
                                            type_: "string".to_string(),
                                            description: Some(
                                                "OpenAI model identifier (e.g. \"gpt-4o\")."
                                                    .to_string(),
                                            ),
                                            ..Default::default()
                                        },
                                    );
                                    p.insert(
                                        "base_url".to_string(),
                                        PropertyDescription {
                                            type_: "string".to_string(),
                                            description: Some(
                                                "Base URL for the OpenAI-compatible API (default: \"https://api.openai.com/v1\")."
                                                    .to_string(),
                                            ),
                                            ..Default::default()
                                        },
                                    );
                                    p.insert(
                                        "temperature".to_string(),
                                        PropertyDescription {
                                            type_: "number".to_string(),
                                            description: Some("Sampling temperature.".to_string()),
                                            ..Default::default()
                                        },
                                    );
                                    p.insert(
                                        "max_tokens".to_string(),
                                        PropertyDescription {
                                            type_: "integer".to_string(),
                                            description: Some(
                                                "Maximum number of tokens to generate.".to_string(),
                                            ),
                                            ..Default::default()
                                        },
                                    );
                                    p.insert(
                                        "timeout_secs".to_string(),
                                        PropertyDescription {
                                            type_: "integer".to_string(),
                                            description: Some(
                                                "Request timeout in seconds (default: 120)."
                                                    .to_string(),
                                            ),
                                            ..Default::default()
                                        },
                                    );
                                    p
                                }),
                                required: Some(vec![
                                    "type".to_string(),
                                    "model".to_string(),
                                ]),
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

            // --- 7. model_unload ---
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

            // --- 8. model_list ---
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

            // --- 9. model_switch ---
            events.insert(
                "model_switch".to_string(),
                EventDescription {
                    description: "Switch the currently active model session by name.".to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "session_name".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some(
                                    "Name of the loaded model session to activate.".to_string(),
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

            // --- 10. model_active_get ---
            events.insert(
                "model_active_get".to_string(),
                EventDescription {
                    description: "Return the name of the currently active model session, or null if none is active."
                        .to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            // --- 11. context_create ---
            events.insert(
                "context_create".to_string(),
                EventDescription {
                    description:
                        "Create a new context in the active model session and set it as active if no context is currently selected."
                            .to_string(),
                    properties: model_context_properties(),
                    required: vec!["system_prompt".to_string()],
                    additional_properties: false,
                },
            );

            // --- 12. context_create_and_switch ---
            events.insert(
                "context_create_and_switch".to_string(),
                EventDescription {
                    description:
                        "Create a new context in the active model session and immediately switch to it."
                            .to_string(),
                    properties: model_context_properties(),
                    required: vec!["system_prompt".to_string()],
                    additional_properties: false,
                },
            );

            // --- 13. context_switch ---
            events.insert(
                "context_switch".to_string(),
                EventDescription {
                    description:
                        "Switch the active context in the current model session to the specified context name."
                            .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "context_name".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Name of the target context to activate.".to_string()),
                                ..Default::default()
                            },
                        );
                        props
                    },
                    required: vec!["context_name".to_string()],
                    additional_properties: false,
                },
            );

            // --- 14. context_delete ---
            events.insert(
                "context_delete".to_string(),
                EventDescription {
                    description:
                        "Delete a context from the active model session, falling back to another context if the deleted one was active."
                            .to_string(),
                    properties: {
                        let mut props = HashMap::new();
                        props.insert(
                            "context_name".to_string(),
                            PropertyDescription {
                                type_: "string".to_string(),
                                description: Some("Name of the context to delete.".to_string()),
                                ..Default::default()
                            },
                        );
                        props
                    },
                    required: vec!["context_name".to_string()],
                    additional_properties: false,
                },
            );

            // --- 15. context_list ---
            events.insert(
                "context_list".to_string(),
                EventDescription {
                    description: "List all context names in the currently active model session."
                        .to_string(),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );

            // --- 16. context_active_get ---
            events.insert(
                "context_active_get".to_string(),
                EventDescription {
                    description:
                        "Return the active context name for the current model session, or null if none is active."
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
