mod chat_meta;
use chat_meta::ChatMeta;
use chryzantema_types::Types;
use extism_pdk::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[host_fn]
extern "ExtismHost" {
    fn read_cache_file(filename: String) -> String;
    fn write_cache_file(filename: String, file_content: String);
}

#[derive(Serialize, Deserialize)]
struct CreateChatPayload {
    chat_id: String,
    meta: ChatMeta,
}
#[derive(Serialize, Deserialize)]
pub struct ChatListItem {
    pub chat_id: String,
    pub title: String,
}

const CHATS_FILE: &str = "chats.json";

#[plugin_fn]
pub fn create_chat(Json(payload): Json<Types>) -> FnResult<Json<Types>> {
    if let Types::Custom(value) = payload {
        // Parse payload into chat_id and meta
        let chat_payload = match serde_json::from_value::<CreateChatPayload>(value) {
            Ok(p) => p,
            Err(_) => return Ok(Json(Types::ErrorMessage("Incorrect payload".to_string()))),
        };

        // 1. Read existing chats.json map or initialize a new BTreeMap
        let mut current_chats: BTreeMap<String, ChatMeta> = unsafe {
            match read_cache_file(CHATS_FILE.to_string()) {
                Ok(existing_content) => serde_json::from_str(&existing_content).unwrap_or_default(),
                Err(_) => BTreeMap::new(),
            }
        };

        // 2. Insert or update the chat metadata
        current_chats.insert(chat_payload.chat_id, chat_payload.meta);

        // 3. Serialize updated map back to JSON string
        let updated_file_content = match serde_json::to_string_pretty(&current_chats) {
            Ok(json) => json,
            Err(_) => {
                return Ok(Json(Types::ErrorMessage(
                    "Failed to serialize chats storage map".to_string(),
                )));
            }
        };

        // 4. Save to host cache storage
        unsafe {
            if let Err(e) = write_cache_file(CHATS_FILE.to_string(), updated_file_content) {
                return Ok(Json(Types::ErrorMessage(format!(
                    "Failed to update chats.json on host: {:?}",
                    e
                ))));
            }
        }

        return Ok(Json(Types::Message(
            "Chat created successfully on host".to_string(),
        )));
    }

    Ok(Json(Types::ErrorMessage("Incorrect datatype".to_string())))
}

#[plugin_fn]
pub fn remove_chat(Json(payload): Json<Types>) -> FnResult<Json<Types>> {
    // 1. Extract target chat_id from message payload
    if let Types::Message(chat_id_to_remove) = payload {
        // 2. Read existing chats database from host cache
        let mut current_chats: BTreeMap<String, ChatMeta> = unsafe {
            match read_cache_file(CHATS_FILE.to_string()) {
                Ok(existing_content) => serde_json::from_str(&existing_content).unwrap_or_default(),
                Err(_) => {
                    return Ok(Json(Types::ErrorMessage(
                        "No chats database file found to remove from".to_string(),
                    )));
                }
            }
        };

        // 3. Attempt to remove the chat key
        if current_chats.remove(&chat_id_to_remove).is_none() {
            return Ok(Json(Types::ErrorMessage(format!(
                "Chat '{}' not found in chats.json",
                chat_id_to_remove
            ))));
        }

        // 4. Reserialize the cleaned-up map
        let updated_file_content = match serde_json::to_string_pretty(&current_chats) {
            Ok(json) => json,
            Err(_) => {
                return Ok(Json(Types::ErrorMessage(
                    "Failed to serialize updated chats mapping".to_string(),
                )));
            }
        };

        // 5. Save updated state back to host storage
        unsafe {
            if let Err(e) = write_cache_file(CHATS_FILE.to_string(), updated_file_content) {
                return Ok(Json(Types::ErrorMessage(format!(
                    "Failed to update chats.json on host storage: {:?}",
                    e
                ))));
            }
        }

        return Ok(Json(Types::Message(format!(
            "Chat '{}' removed successfully from host configuration",
            chat_id_to_remove
        ))));
    }

    Ok(Json(Types::ErrorMessage(
        "Incorrect datatype (Expected Types::Message with chat ID)".to_string(),
    )))
}

#[plugin_fn]
pub fn get_chat(Json(payload): Json<Types>) -> FnResult<Json<Types>> {
    // 1. Extract requested chat_id from payload
    if let Types::Message(chat_id) = payload {
        // 2. Read chats database file from host cache
        let current_chats: BTreeMap<String, ChatMeta> = unsafe {
            match read_cache_file(CHATS_FILE.to_string()) {
                Ok(existing_content) => serde_json::from_str(&existing_content).unwrap_or_default(),
                Err(_) => {
                    return Ok(Json(Types::ErrorMessage(
                        "No chats database file found on host".to_string(),
                    )));
                }
            }
        };

        // 3. Look up entry inside map
        if let Some(entry) = current_chats.get(&chat_id) {
            // 4. Convert entry to serde_json::Value and return in Types::Custom
            match serde_json::to_value(entry) {
                Ok(json_value) => return Ok(Json(Types::Custom(json_value))),
                Err(_) => {
                    return Ok(Json(Types::ErrorMessage(
                        "Failed to serialize chat meta into Custom value".to_string(),
                    )));
                }
            }
        } else {
            return Ok(Json(Types::ErrorMessage(format!(
                "Chat '{}' does not exist in host registry",
                chat_id
            ))));
        }
    }

    Ok(Json(Types::ErrorMessage(
        "Incorrect datatype (Expected Types::Message containing chat ID)".to_string(),
    )))
}

#[plugin_fn]
pub fn list_chats(Json(_payload): Json<Types>) -> FnResult<Json<Types>> {
    // 1. Read chats database file from host cache
    let current_chats: BTreeMap<String, ChatMeta> = unsafe {
        match read_cache_file(CHATS_FILE.to_string()) {
            Ok(existing_content) => serde_json::from_str(&existing_content).unwrap_or_default(),
            Err(_) => BTreeMap::new(), // If file doesn't exist yet, return an empty list
        }
    };

    // 2. Extract chat ID and title pairs
    let chat_list: Vec<ChatListItem> = current_chats
        .into_iter()
        .map(|(chat_id, meta)| ChatListItem {
            chat_id,
            title: meta.title,
        })
        .collect();

    // 3. Convert vector to serde_json::Value and wrap in Types::Custom
    match serde_json::to_value(chat_list) {
        Ok(json_value) => Ok(Json(Types::Custom(json_value))),
        Err(_) => Ok(Json(Types::ErrorMessage(
            "Failed to serialize chat list into Custom value".to_string(),
        ))),
    }
}

#[plugin_fn]
pub fn metadata() -> FnResult<Vec<u8>> {
    // Tool definitions that match the real payloads used by this plugin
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
                                }
                            },
                            "required": ["title", "creation_date", "last_message_date", "messages"],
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
    // Safe because tools json is already defined and can't be changed
    let bytes = serde_json::to_vec(&tools).unwrap();

    Ok(bytes)
}
