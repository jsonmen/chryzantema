use chryzantema_error::PetalError;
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

#[derive(Serialize, Deserialize, Debug)]
pub struct FetchResult {
    pub url: String,
    pub content: String,
}

#[plugin_fn]
pub fn fetch_page(payload: Types) -> FnResult<Types> {
    let fetch_payload = match payload {
        Types::Custom(value) => serde_json::from_value::<FetchPayload>(value.clone())
            .map_err(|e| PetalError::payload_de(&value, e)),
        _ => Err(PetalError::incorrect_dt(
            "Types::Custom".to_string(),
            format!("Types::{:?}", &payload),
        )),
    }?;

    if fetch_payload.url.trim().is_empty() {
        return Err(PetalError::custom("URL cannot be empty"))?;
    }

    // 1. Call the host's HTTP request function to get raw HTML
    let raw_html = unsafe { http_request(fetch_payload.url.clone())? };

    // 2. Convert HTML to clean Markdown using html2text
    let max_width = 100_000;
    let clean_markdown = html2text::from_read(raw_html.as_bytes(), max_width)
        .map_err(|e| PetalError::custom(&format!("HTML parsing failed: {:?}", e)))?;

    // 3. Truncate if necessary to protect the LLM's context window and token costs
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

    let json_value = serde_json::to_value(&result).map_err(|e| PetalError::json_ser(&result, e))?;

    Ok(Types::Custom(json_value))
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

    let bytes = serde_json::to_vec(&tools).map_err(|e| PetalError::json_ser(&tools, e))?;
    Ok(bytes)
}
