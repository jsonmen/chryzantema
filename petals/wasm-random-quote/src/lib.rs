use chryzantema_types::Types;
use extism_pdk::*;
use serde::Deserialize;
// ZenQuotes schema structure
#[derive(Deserialize)]
struct ZenQuote {
    q: String, // quote
    a: String, // author
}

// Declare dependency on the host's secure network helper
#[host_fn]
extern "ExtismHost" {
    fn host_http_get() -> String;
}

#[plugin_fn]
pub fn get_random_quote(_json_input: Json<Types>) -> FnResult<Json<Types>> {
    // 1. Invoke the host function to fetch raw data securely
    let raw_json_string = unsafe { host_http_get()? };

    // 2. Parse the array payload from ZenQuotes
    let quotes: Vec<ZenQuote> = serde_json::from_str(&raw_json_string)?;

    if let Some(item) = quotes.first() {
        let formatted = format!("\"{}\" — {}", item.q, item.a);
        Ok(Json(Types::Message(formatted)))
    } else {
        Ok(Json(Types::ErrorMessage(
            "Empty response from API".to_string(),
        )))
    }
}

#[plugin_fn]
pub fn metadata() -> FnResult<Vec<u8>> {
    // Tool definitions that match the real payloads used by this plugin
    let tools = serde_json::json!([
        {
            "type": "function",
            "function": {
                "name": "get_random_quote",
                "description": "Fetches a random Zen quote from the API and returns it as a formatted string.",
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
