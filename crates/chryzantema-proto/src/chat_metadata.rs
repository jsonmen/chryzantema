use crate::ModelContext;
use serde::{Deserialize, Serialize};

#[cfg(feature = "chat-metadata")]
use time::OffsetDateTime;

#[cfg(feature = "chat-message")]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ChatMessage {
    pub role: String,
    pub message: String,
}

#[cfg(feature = "chat-metadata")]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ChatMetadata {
    pub title: String,
    #[serde(with = "time::serde::rfc3339")]
    pub creation_date: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub last_message_date: OffsetDateTime,
    pub messages: Vec<ChatMessage>,
    pub model_context: ModelContext,
}

#[cfg(feature = "chat-metadata")]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ChatEntry {
    pub chat_id: String,
    #[serde(flatten)]
    pub meta: ChatMetadata,
}

#[cfg(feature = "chat-metadata")]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ChatListItem {
    pub chat_id: String,
    pub title: String,
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(all(test, feature = "chat-message"))]
mod message_tests {
    use super::*;

    #[test]
    fn chat_message_round_trip() {
        let original = ChatMessage {
            role: "assistant".into(),
            message: "Hi! How can I help?".into(),
        };
        let json = serde_json::to_string(&original).unwrap();
        let back: ChatMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(back.role, original.role);
        assert_eq!(back.message, original.message);
    }

    #[test]
    fn chat_message_missing_role_errors() {
        let err = serde_json::from_str::<ChatMessage>(r#"{"message":"x"}"#).unwrap_err();
        assert!(err.to_string().contains("missing field `role`"), "{err}");
    }

    #[test]
    fn chat_message_missing_message_errors() {
        let err = serde_json::from_str::<ChatMessage>(r#"{"role":"user"}"#).unwrap_err();
        assert!(err.to_string().contains("missing field `message`"), "{err}");
    }

    #[test]
    fn chat_message_accepts_empty_strings() {
        let m: ChatMessage = serde_json::from_str(r#"{"role":"","message":""}"#).unwrap();
        assert_eq!(m.role, "");
        assert_eq!(m.message, "");
    }
}

#[cfg(all(test, feature = "chat-metadata"))]
mod metadata_tests {
    use super::*;
    use crate::ToolSettings;
    use time::UtcOffset;
    use time::format_description::well_known::Rfc3339;

    fn dt(s: &str) -> OffsetDateTime {
        OffsetDateTime::parse(s, &Rfc3339).unwrap()
    }

    fn default_model_context() -> ModelContext {
        ModelContext {
            system_prompt: String::new(),
            tool_settings: ToolSettings::default(),
        }
    }

    fn same_instant(a: OffsetDateTime, b: OffsetDateTime) {
        assert_eq!(
            a.unix_timestamp_nanos(),
            b.unix_timestamp_nanos(),
            "different instants: {a} vs {b}",
        );
    }

    #[test]
    fn chat_metadata_serializes_dates_as_rfc3339() {
        let meta = ChatMetadata {
            title: "t".into(),
            creation_date: dt("2023-11-01T12:34:56Z"),
            last_message_date: dt("2023-11-02T08:00:00Z"),
            messages: vec![],
            model_context: default_model_context(),
        };

        let v = serde_json::to_value(&meta).unwrap();
        assert_eq!(v["creation_date"], "2023-11-01T12:34:56Z");
        assert_eq!(v["last_message_date"], "2023-11-02T08:00:00Z");
    }

    #[test]
    fn chat_metadata_accepts_utc_z_suffix() {
        let json = r#"{
            "title": "t",
            "creation_date": "2023-11-01T12:34:56Z",
            "last_message_date": "2023-11-02T08:00:00Z",
            "messages": [],
            "model_context": {
                "system_prompt": ""
            }
        }"#;
        let meta: ChatMetadata = serde_json::from_str(json).unwrap();
        same_instant(meta.creation_date, dt("2023-11-01T12:34:56Z"));
        assert_eq!(meta.creation_date.offset(), UtcOffset::UTC);
    }

    #[test]
    fn chat_metadata_accepts_explicit_offset() {
        let json = r#"{
            "title": "t",
            "creation_date": "2023-01-01T12:00:00+02:00",
            "last_message_date": "2023-01-01T12:00:00+02:00",
            "messages": [],
            "model_context": {
                "system_prompt": ""
            }
        }"#;
        let meta: ChatMetadata = serde_json::from_str(json).unwrap();
        same_instant(meta.creation_date, dt("2023-01-01T10:00:00Z"));
        assert_eq!(meta.creation_date.offset().whole_hours(), 2);
        assert_eq!(meta.creation_date.hour(), 12);
    }

    #[test]
    fn chat_metadata_preserves_non_utc_offset_on_round_trip() {
        let original = ChatMetadata {
            title: "t".into(),
            creation_date: dt("2023-06-15T08:30:00+05:30"),
            last_message_date: dt("2023-06-15T08:30:00+05:30"),
            messages: vec![],
            model_context: default_model_context(),
        };

        let json = serde_json::to_string(&original).unwrap();
        assert!(json.contains("+05:30"), "offset lost: {json}");

        let back: ChatMetadata = serde_json::from_str(&json).unwrap();
        assert_eq!(back.creation_date.offset(), original.creation_date.offset());
    }

    // ---------------- rejected inputs ----------------

    #[test]
    fn chat_metadata_rejects_non_rfc3339_date_string() {
        let json = r#"{
            "title": "t",
            "creation_date": "not a date",
            "last_message_date": "2023-01-01T00:00:00Z",
            "messages": [],
            "model_context": {
                "system_prompt": ""
            }
        }"#;
        let err = serde_json::from_str::<ChatMetadata>(json).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.to_lowercase().contains("format") || msg.to_lowercase().contains("parse"),
            "unexpected error: {msg}",
        );
    }

    #[test]
    fn chat_metadata_rejects_integer_for_date() {
        let json = r#"{
            "title": "t",
            "creation_date": 1698845696,
            "last_message_date": 1698845696,
            "messages": [],
            "model_context": {
                "system_prompt": ""
            }
        }"#;
        assert!(serde_json::from_str::<ChatMetadata>(json).is_err());
    }

    #[test]
    fn chat_metadata_missing_required_field_errors() {
        let json = r#"{"title": "t"}"#;
        let err = serde_json::from_str::<ChatMetadata>(json).unwrap_err();
        assert!(err.to_string().contains("missing field"), "{err}");
    }

    // ---------------- round trips ----------------

    #[test]
    fn chat_metadata_round_trip_with_messages() {
        let original = ChatMetadata {
            title: "Conversation".into(),
            creation_date: dt("2023-11-01T12:34:56Z"),
            last_message_date: dt("2023-11-02T08:00:00Z"),
            messages: vec![
                ChatMessage {
                    role: "system".into(),
                    message: "You are a helpful assistant.".into(),
                },
                ChatMessage {
                    role: "user".into(),
                    message: "Hi".into(),
                },
                ChatMessage {
                    role: "assistant".into(),
                    message: "Hello!".into(),
                },
            ],
            model_context: default_model_context(),
        };

        let json = serde_json::to_string(&original).unwrap();
        let back: ChatMetadata = serde_json::from_str(&json).unwrap();

        assert_eq!(back.title, original.title);
        same_instant(back.creation_date, original.creation_date);
        same_instant(back.last_message_date, original.last_message_date);
        assert_eq!(back.messages.len(), original.messages.len());
        for (got, want) in back.messages.iter().zip(&original.messages) {
            assert_eq!(got.role, want.role);
            assert_eq!(got.message, want.message);
        }
    }

    #[test]
    fn chat_metadata_round_trip_with_empty_messages() {
        let original = ChatMetadata {
            title: "empty".into(),
            creation_date: dt("2023-01-01T00:00:00Z"),
            last_message_date: dt("2023-01-01T00:00:00Z"),
            messages: Vec::new(),
            model_context: default_model_context(),
        };

        let json = serde_json::to_string(&original).unwrap();
        let back: ChatMetadata = serde_json::from_str(&json).unwrap();
        assert!(back.messages.is_empty());
    }
}
