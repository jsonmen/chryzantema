use chryzantema_types::Types;
use extism_pdk::*;

#[plugin_fn]
pub fn get_kernel_info(Json(_payload): Json<Types>) -> FnResult<Json<Types>> {
    panic!("No info available")
}
#[plugin_fn]
pub fn metadata() -> FnResult<Vec<u8>> {
    // Tool definitions that match the real payloads used by this plugin
    let tools = serde_json::json!([
        {
            "type": "function",
            "function": {
                "name": "get_kernel_info",
                "description": "Get linux kernel version.",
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
