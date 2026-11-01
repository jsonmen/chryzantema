use chryzantema_types::Types;
use extism_pdk::*;
use serde::{Deserialize, Serialize};
#[host_fn]
extern "ExtismHost" {
    fn http_request(url: String) -> String; // json string response
}

#[derive(Serialize, Deserialize)]
pub struct SearchPayload {
    pub query: String,
    #[serde(default = "default_searxng_url")]
    pub searxng_url: String,
}

fn default_searxng_url() -> String {
    "http://127.0.0.1:8888/search".to_string()
}

#[derive(Serialize, Deserialize)]
struct SearXNGResult {
    title: Option<String>,
    url: Option<String>,
    content: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct SearXNGResponse {
    results: Vec<SearXNGResult>,
}

#[derive(Serialize, Deserialize)]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    pub content: String,
}

/// A simple, dependency-free URL encoder for search queries
fn url_encode(s: &str) -> String {
    let mut encoded = String::new();
    for c in s.chars() {
        match c {
            ' ' => encoded.push('+'),
            '!' | '#' | '$' | '&' | '\'' | '(' | ')' | '*' | '+' | ',' | '/' | ':' | ';' | '='
            | '?' | '@' | '[' | ']' => {
                encoded.push_str(&format!("%{:02X}", c as u32));
            }
            _ if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' || c == '~' => {
                encoded.push(c);
            }
            _ => {
                for b in c.to_string().as_bytes() {
                    encoded.push_str(&format!("%{:02X}", b));
                }
            }
        }
    }
    encoded
}

#[plugin_fn]
pub fn search(Json(payload): Json<Types>) -> FnResult<Json<Types>> {
    if let Types::Custom(value) = payload {
        let search_payload: SearchPayload = match serde_json::from_value(value) {
            Ok(p) => p,
            Err(_) => return Ok(Json(Types::ErrorMessage("Incorrect payload".to_string()))),
        };

        if search_payload.query.trim().is_empty() {
            return Ok(Json(Types::ErrorMessage(
                "Query cannot be empty".to_string(),
            )));
        }

        // Build the SearXNG search URL with JSON format requested
        let encoded_query = url_encode(&search_payload.query);
        let search_url = format!(
            "{}?q={}&format=json",
            search_payload.searxng_url, encoded_query
        );

        // Call the host's HTTP request function
        let response_str = unsafe { http_request(search_url).unwrap() };

        // Parse the SearXNG JSON response
        let searxng_response: SearXNGResponse = match serde_json::from_str(&response_str) {
            Ok(res) => res,
            Err(e) => {
                return Ok(Json(Types::ErrorMessage(format!(
                    "Failed to parse SearXNG response: {:?}",
                    e
                ))));
            }
        };

        // Map to our simplified SearchResult struct (only title, url, content)
        let simplified_results: Vec<SearchResult> = searxng_response
            .results
            .into_iter()
            .map(|r| SearchResult {
                title: r.title.unwrap_or_default(),
                url: r.url.unwrap_or_default(),
                content: r.content.unwrap_or_default(),
            })
            .collect();

        match serde_json::to_value(simplified_results) {
            Ok(json_value) => Ok(Json(Types::Custom(json_value))),
            Err(_) => Ok(Json(Types::ErrorMessage(
                "Failed to serialize search results".to_string(),
            ))),
        }
    } else {
        Ok(Json(Types::ErrorMessage("Incorrect datatype".to_string())))
    }
}

#[plugin_fn]
pub fn metadata() -> FnResult<Vec<u8>> {
    let tools = serde_json::json!([
        {
            "type": "function",
            "function": {
                "name": "search",
                "description": "Search the web using a SearXNG instance. Returns simplified results containing only title, url, and content.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "The search query string"
                        },
                        "searxng_url": {
                            "type": "string",
                            "description": "The URL of the SearXNG instance (e.g., 'http://127.0.0.1:8080/search'). Defaults to 'http://127.0.0.1:8080/search' if not provided."
                        }
                    },
                    "required": ["query"],
                    "additionalProperties": false
                }
            }
        }
    ]);

    // Safe because tools json is statically defined and valid
    let bytes = serde_json::to_vec(&tools).unwrap();
    Ok(bytes)
}
