use chryzantema_proto::{PetalConfig, configuration};
use chryzantema_types::Types;
use extism_pdk::*;

#[host_fn]
extern "ExtismHost" {
    fn stream_init() -> String;
    fn request_approval(message: String) -> String;
    fn stream_send(stream_id: String, json_value: String);
    fn stream_flush(stream_id: String);
}

#[plugin_fn]
pub fn app_req(_payload: Json<Types>) -> FnResult<Types> {
    let app_res =
        unsafe { request_approval("This is request to verify approval on wasm".to_string())? };
    if app_res == "y" {
        Ok(Types::Value(serde_json::Value::String(
            "Request was approved".to_string(),
        )))
    } else {
        Ok(Types::Value(serde_json::Value::String(
            "Request wasn't approved".to_string(),
        )))
    }
}

#[plugin_fn]
pub fn stream_test(_payload: Json<Types>) -> FnResult<Types> {
    let stream_id = unsafe { stream_init()? };
    for i in 0..65 {
        let item = Types::Value(serde_json::Value::String(format!("value {}", i)));
        unsafe {
            stream_send(stream_id.clone(), serde_json::to_string(&item)?)?;
        }
    }
    unsafe { stream_flush(stream_id)? };
    Ok(Types::Value(serde_json::Value::String(
        "Stream is done".to_string(),
    )))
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
