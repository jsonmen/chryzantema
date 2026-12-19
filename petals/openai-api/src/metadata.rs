use chryzantema_proto::{EventDescription, PetalMetadata, PropertyDescription};
use std::collections::HashMap;

pub fn chat_message_property() -> PropertyDescription {
    PropertyDescription {
        type_: "object".into(),
        description: Some("A single chat message.".into()),
        properties: Some(HashMap::from([
            (
                "role".into(),
                PropertyDescription {
                    type_: "string".into(),
                    description: Some(
                        "Role of the message sender (e.g. \"user\", \"assistant\", \"system\")."
                            .into(),
                    ),
                    ..Default::default()
                },
            ),
            (
                "message".into(),
                PropertyDescription {
                    type_: "string".into(),
                    description: Some("Content of the message.".into()),
                    ..Default::default()
                },
            ),
        ])),
        required: Some(vec!["role".into(), "message".into()]),
        additional_properties: Some(false),
        ..Default::default()
    }
}

pub fn string_array_property(description: &str) -> PropertyDescription {
    PropertyDescription {
        type_: "array".into(),
        description: Some(description.into()),
        items: Some(Box::new(PropertyDescription {
            type_: "string".into(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

/// Aligns with `ToolSettings` (`allow_tools`, `ask_tools`, `deny_tools`,
/// plus legacy `tool_allowlist` / `tool_blocklist`).
pub fn tool_settings_properties() -> HashMap<String, PropertyDescription> {
    HashMap::from([
        (
            "tool_allowlist".into(),
            string_array_property("Optional list of allowed tool names."),
        ),
        (
            "tool_blocklist".into(),
            string_array_property("Optional list of blocked tool names."),
        ),
        (
            "allow_tools".into(),
            string_array_property("Optional list of tools allowed at runtime."),
        ),
        (
            "ask_tools".into(),
            string_array_property("Optional list of tools requiring confirmation at runtime."),
        ),
        (
            "deny_tools".into(),
            string_array_property("Optional list of tools denied at runtime."),
        ),
    ])
}

pub fn model_context_properties() -> HashMap<String, PropertyDescription> {
    let mut props = HashMap::from([(
        "system_prompt".into(),
        PropertyDescription {
            type_: "string".into(),
            description: Some("System prompt for the context.".into()),
            ..Default::default()
        },
    )]);
    props.extend(tool_settings_properties());
    props
}

pub fn empty_event(description: &str) -> EventDescription {
    EventDescription {
        description: description.into(),
        properties: HashMap::new(),
        required: vec![],
        additional_properties: false,
    }
}

pub fn string_field_event(
    description: &str,
    field: &str,
    field_description: &str,
) -> EventDescription {
    EventDescription {
        description: description.into(),
        properties: HashMap::from([(
            field.into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some(field_description.into()),
                ..Default::default()
            },
        )]),
        required: vec![field.into()],
        additional_properties: false,
    }
}

pub fn ask_event(description: &str) -> EventDescription {
    EventDescription {
        description: description.into(),
        properties: HashMap::from([
            (
                "role".into(),
                PropertyDescription {
                    type_: "string".into(),
                    description: Some(
                        "Role of the message sender (e.g. \"user\", \"assistant\", \"system\")."
                            .into(),
                    ),
                    ..Default::default()
                },
            ),
            (
                "message".into(),
                PropertyDescription {
                    type_: "string".into(),
                    description: Some("Content of the message.".into()),
                    ..Default::default()
                },
            ),
        ]),
        required: vec!["role".into(), "message".into()],
        additional_properties: false,
    }
}

pub fn chat_load_event(description: &str) -> EventDescription {
    let mut props = HashMap::from([
        (
            "title".into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some("Human-readable title of the chat.".into()),
                ..Default::default()
            },
        ),
        (
            "creation_date".into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some("Chat creation timestamp formatted as RFC 3339.".into()),
                ..Default::default()
            },
        ),
        (
            "last_message_date".into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some("Timestamp of the last message formatted as RFC 3339.".into()),
                ..Default::default()
            },
        ),
        (
            "messages".into(),
            PropertyDescription {
                type_: "array".into(),
                description: Some("Ordered list of chat messages to load.".into()),
                items: Some(Box::new(chat_message_property())),
                ..Default::default()
            },
        ),
    ]);
    props.extend(tool_settings_properties());

    EventDescription {
        description: description.into(),
        properties: props,
        required: vec![
            "title".into(),
            "creation_date".into(),
            "last_message_date".into(),
            "messages".into(),
        ],
        additional_properties: false,
    }
}

pub fn chat_mode_set_event(description: &str) -> EventDescription {
    EventDescription {
        description: description.into(),
        properties: HashMap::from([(
            "enabled".into(),
            PropertyDescription {
                type_: "boolean".into(),
                description: Some(
                    "Whether chat mode should be enabled (true) or disabled (false).".into(),
                ),
                ..Default::default()
            },
        )]),
        required: vec!["enabled".into()],
        additional_properties: false,
    }
}

pub fn model_load_event(
    description: &str,
    params_description: &str,
    params_properties: HashMap<String, PropertyDescription>,
    params_required: Vec<String>,
) -> EventDescription {
    EventDescription {
        description: description.into(),
        properties: HashMap::from([
            (
                "model_name".into(),
                PropertyDescription {
                    type_: "string".into(),
                    description: Some(
                        "Desired session name for the model (suffixed with --N if already in use)."
                            .into(),
                    ),
                    ..Default::default()
                },
            ),
            (
                "system_prompt".into(),
                PropertyDescription {
                    type_: "string".into(),
                    description: Some("System prompt associated with the model metadata.".into()),
                    ..Default::default()
                },
            ),
            (
                "params".into(),
                PropertyDescription {
                    type_: "object".into(),
                    description: Some(params_description.into()),
                    properties: Some(params_properties),
                    required: Some(params_required),
                    additional_properties: Some(false),
                    ..Default::default()
                },
            ),
        ]),
        required: vec!["model_name".into(), "system_prompt".into(), "params".into()],
        additional_properties: false,
    }
}

pub fn insert_common_events(events: &mut HashMap<String, EventDescription>, chat_mode_desc: &str) {
    events.insert(
        "ask".into(),
        ask_event(
            "Send a message to the active context of the currently active model session and return the response text.",
        ),
    );
    events.insert(
        "chat_load".into(),
        chat_load_event(
            "Load chat metadata and history into the active model session (creating a context if none exists).",
        ),
    );
    events.insert(
        "chat_history_get".into(),
        empty_event(
            "Return the message history of the active context for the currently active model.",
        ),
    );
    events.insert(
        "chat_history_clear".into(),
        empty_event(
            "Clear the message history of the active context for the currently active model.",
        ),
    );
    events.insert("chat_mode_set".into(), chat_mode_set_event(chat_mode_desc));
    events.insert(
        "model_unload".into(),
        string_field_event(
            "Unload a loaded model session by name and fall back to another loaded session if it was active.",
            "model_name",
            "Name of the model session to unload.",
        ),
    );
    events.insert(
        "model_list".into(),
        empty_event("Return a list of all currently loaded model session names."),
    );
    events.insert(
        "model_switch".into(),
        string_field_event(
            "Switch the active model session to an already-loaded session by name.",
            "session_name",
            "Name of the existing session to make active.",
        ),
    );
    events.insert(
        "model_active_get".into(),
        empty_event(
            "Return the name of the currently active model session, or null if none is active.",
        ),
    );
    events.insert(
        "context_create".into(),
        EventDescription {
            description: "Create a new context session in the active model and set it as active if none is currently selected.".into(),
            properties: model_context_properties(),
            required: vec!["system_prompt".into()],
            additional_properties: false,
        },
    );
    events.insert(
        "context_create_and_switch".into(),
        EventDescription {
            description:
                "Create a new context session in the active model and immediately switch to it."
                    .into(),
            properties: model_context_properties(),
            required: vec!["system_prompt".into()],
            additional_properties: false,
        },
    );
    events.insert(
        "context_switch".into(),
        string_field_event(
            "Switch the active context session in the current model to the specified context name.",
            "context_name",
            "Name of the target context session.",
        ),
    );
    events.insert(
        "context_delete".into(),
        string_field_event(
            "Delete a context session from the active model, falling back to another context if it was active.",
            "context_name",
            "Name of the context session to delete.",
        ),
    );
    events.insert(
        "context_list".into(),
        empty_event("List all context session names for the currently active model."),
    );
    events.insert(
        "context_active_get".into(),
        empty_event(
            "Return the active context session name for the currently active model, or null if none is set.",
        ),
    );
}

fn openai_params_properties() -> HashMap<String, PropertyDescription> {
    HashMap::from([
        (
            "type".into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some("Must be \"OpenAiApi\".".into()),
                enum_values: Some(vec!["OpenAiApi".into()]),
                ..Default::default()
            },
        ),
        (
            "model".into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some("OpenAI model identifier (e.g. \"gpt-4o\").".into()),
                ..Default::default()
            },
        ),
        (
            "base_url".into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some(
                    "Base URL for the OpenAI-compatible API (default: \"https://api.openai.com/v1\")."
                        .into(),
                ),
                ..Default::default()
            },
        ),
        (
            "temperature".into(),
            PropertyDescription {
                type_: "number".into(),
                description: Some("Sampling temperature.".into()),
                ..Default::default()
            },
        ),
        (
            "max_tokens".into(),
            PropertyDescription {
                type_: "integer".into(),
                description: Some("Maximum number of tokens to generate.".into()),
                ..Default::default()
            },
        ),
        (
            "timeout_secs".into(),
            PropertyDescription {
                type_: "integer".into(),
                description: Some("Request timeout in seconds (default: 120).".into()),
                ..Default::default()
            },
        ),
    ])
}

pub fn metadata() -> PetalMetadata {
    let mut events: HashMap<String, EventDescription> = HashMap::new();
    insert_common_events(
        &mut events,
        "Enable or disable chat mode across all contexts of the currently active model session.",
    );

    events.insert(
        "model_load".into(),
        model_load_event(
            "Load an OpenAI API model session, verify API key availability, and set it as the active model. Only ModelParameters::OpenAiApi is supported.",
            "Model parameters. Must use type \"OpenAiApi\".",
            openai_params_properties(),
            vec!["type".into(), "model".into()],
        ),
    );

    PetalMetadata {
        name: "openai".into(),
        events,
    }
}
