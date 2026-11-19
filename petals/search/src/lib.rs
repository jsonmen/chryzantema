use chryzantema_error::PetalError;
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

#[derive(Serialize, Deserialize, Debug)]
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
pub fn search(payload: Types) -> FnResult<Types> {
    let search_payload = match payload {
        Types::Custom(value) => serde_json::from_value::<SearchPayload>(value.clone())
            .map_err(|e| PetalError::payload_de(&value, e)),
        _ => Err(PetalError::incorrect_dt(
            "Types::Custom".to_string(),
            format!("Types::{:?}", &payload),
        )),
    }?;

    if search_payload.query.trim().is_empty() {
        return Err(PetalError::custom("Query cannot be empty"))?;
    }

    // Build the SearXNG search URL with JSON format requested
    let encoded_query = url_encode(&search_payload.query);
    let search_url = format!(
        "{}?q={}&format=json",
        search_payload.searxng_url, encoded_query
    );

    // Call the host's HTTP request function
    let response_str = unsafe { http_request(search_url)? };

    // Parse the SearXNG JSON response
    let searxng_response: SearXNGResponse =
        serde_json::from_str(&response_str).map_err(|e| PetalError::json_de(&response_str, e))?;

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

    let json_value = serde_json::to_value(&simplified_results)
        .map_err(|e| PetalError::json_ser(&simplified_results, e))?;

    Ok(Types::Custom(json_value))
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

    let bytes = serde_json::to_vec(&tools).map_err(|e| PetalError::json_ser(&tools, e))?;
    Ok(bytes)
}
