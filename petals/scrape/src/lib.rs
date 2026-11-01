use chryzantema_types::Types;
use extism_pdk::*;
use serde::{Deserialize, Serialize};

#[host_fn]
extern "ExtismHost" {
    // Returns the raw HTML string response from the host
    fn http_request(url: String) -> String;
}

#[derive(Serialize, Deserialize)]
pub struct FetchPayload {
    pub url: String,
}

#[derive(Serialize, Deserialize)]
pub struct FetchResult {
    pub url: String,
    pub content: String,
}

#[plugin_fn]
pub fn fetch_page(Json(payload): Json<Types>) -> FnResult<Json<Types>> {
    if let Types::Custom(value) = payload {
        let fetch_payload: FetchPayload = match serde_json::from_value(value) {
            Ok(p) => p,
            Err(_) => {
                return Ok(Json(Types::ErrorMessage(
                    "Incorrect payload. Expected {\"url\": \"...\"}".to_string(),
                )));
            }
        };

        if fetch_payload.url.trim().is_empty() {
            return Ok(Json(Types::ErrorMessage("URL cannot be empty".to_string())));
        }

        // 1. Call the host's HTTP request function to get raw HTML
        let raw_html = unsafe { http_request(fetch_payload.url.clone()).unwrap() };

        // 2. Convert HTML to clean Markdown using html2text
        // This automatically strips <script>, <style>, and boilerplate.
        // The second argument is the max line width for text wrapping.
        let max_width = 100_000;
        let clean_markdown = html2text::from_read(raw_html.as_bytes(), max_width)?;

        // 3. Truncate if necessary to protect the LLM's context window and token costs
        // ~15,000 chars is roughly 4k-5k tokens, a safe limit for most models.
        let max_chars = 15000;
        let final_content = if clean_markdown.len() > max_chars {
            format!(
                "{}\n\n[Content truncated due to length limits]",
                &clean_markdown[..max_chars]
            )
        } else {
            clean_markdown
        };

        let result = FetchResult {
            url: fetch_payload.url,
            content: final_content,
        };

        match serde_json::to_value(result) {
            Ok(json_value) => Ok(Json(Types::Custom(json_value))),
            Err(_) => Ok(Json(Types::ErrorMessage(
                "Failed to serialize fetch result".to_string(),
            ))),
        }
    } else {
        Ok(Json(Types::ErrorMessage(
            "Incorrect datatype. Expected Custom type with url.".to_string(),
        )))
    }
}

#[plugin_fn]
pub fn metadata() -> FnResult<Vec<u8>> {
    let tools = serde_json::json!([
        {
            "type": "function",
            "function": {
                "name": "fetch_page",
                "description": "Fetches a web page by URL, extracts clean text/markdown, and returns it.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": {
                            "type": "string",
                            "description": "The URL of the web page to fetch and extract text from."
                        }
                    },
                    "required": ["url"],
                    "additionalProperties": false
                }
            }
        }
    ]);

    // Safe because tools json is statically defined and valid
    let bytes = serde_json::to_vec(&tools).unwrap();
    Ok(bytes)
}
