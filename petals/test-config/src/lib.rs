use chryzantema_proto::{PetalConfig, configuration};
use chryzantema_types::Types;
use extism_pdk::*;

#[plugin_fn]
pub fn print(Json(_payload): Json<Types>) -> FnResult<Json<Types>> {
    let smessage = config::get("print")?.unwrap();
    let message: String = serde_json::from_str(&smessage)?;
    Ok(Json(Types::Value(serde_json::Value::String(message))))
}

#[plugin_fn]
pub fn metadata() -> FnResult<Vec<u8>> {
    let tools = serde_json::json!([
        {
            "type": "function",
            "function": {
                "name": "print",
                "description": "Returns message specified in config",
                "parameters": {
                    "type": "object",
                    "properties": {
                    },
                    "required": [],
                    "additionalProperties": false
                }
            }
        }
    ]);

    // Safe because tools json is statically defined and valid
    let bytes = serde_json::to_vec(&tools).unwrap();
    Ok(bytes)
}

#[plugin_fn]
pub fn config() -> FnResult<Json<PetalConfig>> {
    let config = configuration! {"print" => ("String to Output", "Hello World!")};
    Ok(Json(config.unwrap()))
}
