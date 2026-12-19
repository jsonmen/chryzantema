#![recursion_limit = "256"]
use chryzantema_error::PetalError;
use chryzantema_proto::{ChatEntry, ChatListItem, ChatMetadata};
use chryzantema_types::Types;
use extism_pdk::*;
use std::collections::BTreeMap;

#[host_fn]
extern "ExtismHost" {
    fn read_cache_file(filename: String) -> String;
    fn write_cache_file(filename: String, file_content: String) -> String;
}

const CHATS_FILE: &str = "chats.json";

fn load_chats_map() -> Result<BTreeMap<String, ChatMetadata>, extism_pdk::Error> {
    let json_content = unsafe { read_cache_file(CHATS_FILE.to_string())? };
    if json_content.trim().is_empty() {
        return Ok(BTreeMap::new());
    }
    let map: BTreeMap<String, ChatMetadata> =
        serde_json::from_str(&json_content).map_err(|e| PetalError::json_de(&json_content, e))?;
    Ok(map)
}

fn save_chats_map(chats: &BTreeMap<String, ChatMetadata>) -> Result<(), extism_pdk::Error> {
    let updated_file_content =
        serde_json::to_string_pretty(chats).map_err(|e| PetalError::json_ser(chats, e))?;
    unsafe {
        let _ = write_cache_file(CHATS_FILE.to_string(), updated_file_content)?;
    };
    Ok(())
}

#[plugin_fn]
pub fn create_chat(payload: Types) -> FnResult<Types> {
    let chat_payload = match payload {
        Types::Value(value) => serde_json::from_value::<ChatEntry>(value.clone())
            .map_err(|e| PetalError::payload_de(&value, e)),
        _ => Err(PetalError::incorrect_dt(
            "Types::Value".to_string(),
            format!("Types::{:?}", &payload),
        )),
    }?;

    let mut current_chats = load_chats_map()?;
    current_chats.insert(chat_payload.chat_id, chat_payload.meta);
    save_chats_map(&current_chats)?;

    Ok(Types::Success)
}

#[plugin_fn]
pub fn remove_chat(payload: Types) -> FnResult<Types> {
    let chat_id_to_remove = match payload {
        Types::Value(serde_json::Value::String(m)) => m,
        _ => {
            return Err(PetalError::incorrect_dt(
                "Types::Value(String) (chat ID)".to_string(),
                format!("Types::{:?}", &payload),
            ))?;
        }
    };

    let mut current_chats = load_chats_map()?;
    if current_chats.remove(&chat_id_to_remove).is_none() {
        return Err(PetalError::custom(&format!(
            "Chat '{}' not found in chats.json",
            chat_id_to_remove
        )))?;
    }

    save_chats_map(&current_chats)?;
    Ok(Types::Success)
}

#[plugin_fn]
pub fn get_chat(payload: Types) -> FnResult<Types> {
    let chat_id = match payload {
        Types::Value(serde_json::Value::String(m)) => m,
        _ => {
            return Err(PetalError::incorrect_dt(
                "Types::Value(String) (chat ID)".to_string(),
                format!("Types::{:?}", &payload),
            ))?;
        }
    };

    let current_chats = load_chats_map()?;
    if let Some(entry) = current_chats.get(&chat_id) {
        let json_value = serde_json::to_value(entry).map_err(|e| PetalError::json_ser(entry, e))?;
        Ok(Types::Value(json_value))
    } else {
        Err(PetalError::custom(&format!(
            "Chat '{}' does not exist in host registry",
            chat_id
        )))?
    }
}

#[plugin_fn]
pub fn list_chats(_payload: Types) -> FnResult<Types> {
    let current_chats = load_chats_map()?;
    let chat_list: Vec<ChatListItem> = current_chats
        .into_iter()
        .map(|(chat_id, meta)| ChatListItem {
            chat_id,
            title: meta.title,
        })
        .collect();

    let json_value =
        serde_json::to_value(&chat_list).map_err(|e| PetalError::json_ser(&chat_list, e))?;

    Ok(Types::Value(json_value))
}

#[plugin_fn]
pub fn metadata() -> FnResult<Vec<u8>> {
    let tools = serde_json::json!([
        {
            "type": "function",
            "function": {
                "name": "create_chat",
                "description": "Create or update a chat entry with the given ID and metadata.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "chat_id": {
                            "type": "string",
                            "description": "Unique identifier of the chat"
                        },
                        "meta": {
                            "type": "object",
                            "description": "Chat metadata",
                            "properties": {
                                "title": {
                                    "type": "string",
                                    "description": "Title of the chat"
                                },
                                "creation_date": {
                                    "type": "string",
                                    "description": "ISO-8601 creation timestamp"
                                },
                                "last_message_date": {
                                    "type": "string",
                                    "description": "ISO-8601 timestamp of the last message"
                                },
                                "messages": {
                                    "type": "array",
                                    "description": "List of messages in the chat",
                                    "items": {
                                        "type": "object",
                                        "properties": {
                                            "role": {
                                                "type": "string",
                                                "description": "Role of the speaker (e.g. user, assistant)"
                                            },
                                            "message": {
                                                "type": "string",
                                                "description": "Content of the message"
                                            }
                                        },
                                        "required": ["role", "message"],
                                        "additionalProperties": false
                                    }
                                },
                                "model_context": {
                                    "type": "object",
                                    "description": "Model context and tool settings for the chat",
                                    "properties": {
                                        "system_prompt": {
                                            "type": "string",
                                            "description": "System prompt for the model"
                                        },
                                        "tool_settings": {
                                            "type": "object",
                                            "description": "Tool allow/block/approval settings",
                                            "properties": {
                                                "tool_allowlist": { "type": ["array", "null"], "items": { "type": "string" } },
                                                "tool_blocklist": { "type": ["array", "null"], "items": { "type": "string" } },
                                                "allow_tools":    { "type": ["array", "null"], "items": { "type": "string" } },
                                                "ask_tools":      { "type": ["array", "null"], "items": { "type": "string" } },
                                                "deny_tools":     { "type": ["array", "null"], "items": { "type": "string" } }
                                            },
                                            "additionalProperties": false
                                        }
                                    },
                                    "required": ["system_prompt"],
                                    "additionalProperties": false
                                }
                            },
                            "required": ["title", "creation_date", "last_message_date", "messages", "model_context"],
                            "additionalProperties": false
                        }
                    },
                    "required": ["chat_id", "meta"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "remove_chat",
                "description": "Remove a chat by its ID.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "chat_id": {
                            "type": "string",
                            "description": "ID of the chat to remove"
                        }
                    },
                    "required": ["chat_id"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "get_chat",
                "description": "Retrieve the full metadata of a chat by its ID.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "chat_id": {
                            "type": "string",
                            "description": "ID of the chat to retrieve"
                        }
                    },
                    "required": ["chat_id"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "list_chats",
                "description": "List all available chats (returns chat_id + title for each).",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "required": [],
                    "additionalProperties": false
                }
            }
        }
    ]);

    let bytes = serde_json::to_vec(&tools).map_err(|e| PetalError::json_ser(&tools, e))?;
    Ok(bytes)
}
