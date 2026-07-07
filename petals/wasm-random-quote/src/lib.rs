use chryzantema_types::Types;
use extism_pdk::*;
use serde::{Deserialize, Serialize};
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
