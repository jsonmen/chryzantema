mod model_meta;
use chryzantema_types::Types;
use extism_pdk::*;
use model_meta::ModelMeta;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[host_fn]
extern "ExtismHost" {
    fn download_hf_model(repo_path: String, filename: String) -> String;
    fn read_cache_file(filename: String) -> String;
    fn write_cache_file(filename: String, file_content: String);
}

#[derive(Serialize, Deserialize)]
struct Payload {
    model_name: String,
    system_prompt: String,
    meta: ModelMeta,
}
#[derive(Serialize, Deserialize)]
struct ModelEntry {
    system_prompt: String,
    meta: ModelMeta,
}

#[plugin_fn]
pub fn add_model(Json(payload): Json<Types>) -> FnResult<Json<Types>> {
    if let Types::Custom(value) = payload {
        // Parse raw payload
        let mut model_payload = match serde_json::from_value::<Payload>(value) {
            Ok(p) => p,
            Err(_) => return Ok(Json(Types::ErrorMessage("Incorrect payload".to_string()))),
        };

        // 1. Convert Hugging Face meta to LlamaCpp by using the host's downloader
        if let ModelMeta::HuggingFace {
            repo_path,
            filename,
            params,
        } = model_payload.meta
        {
            unsafe {
                match download_hf_model(repo_path, filename) {
                    Ok(local_path) => {
                        if local_path.is_empty() {
                            return Ok(Json(Types::ErrorMessage(
                                "Hugging Face downloaded returned an empty path".to_string(),
                            )));
                        }

                        // Transform to plain LlamaCpp metadata
                        model_payload.meta = ModelMeta::LlamaCpp {
                            path: local_path,
                            params,
                        };
                    }
                    Err(e) => {
                        return Ok(Json(Types::ErrorMessage(format!(
                            "Hugging Face download failed on host: {:?}",
                            e
                        ))));
                    }
                }
            }
        }

        // --- 2. Read the existing models.json map or create a new one ---
        let mut current_models: BTreeMap<String, ModelEntry> = unsafe {
            match read_cache_file("models.json".to_string()) {
                Ok(existing_content) => {
                    // Try parsing the existing file; fallback to empty map if file is empty/malformed
                    serde_json::from_str(&existing_content).unwrap_or_default()
                }
                Err(_) => {
                    // If the file does not exist yet, start a fresh map
                    BTreeMap::new()
                }
            }
        };

        // --- 3. Append your new model key and its entries ---
        current_models.insert(
            model_payload.model_name,
            ModelEntry {
                system_prompt: model_payload.system_prompt,
                meta: model_payload.meta,
            },
        );

        // --- 4. Serialize the entire updated map back to a JSON string ---
        let updated_file_content = match serde_json::to_string_pretty(&current_models) {
            Ok(json) => json,
            Err(_) => {
                return Ok(Json(Types::ErrorMessage(
                    "Failed to serialize entire models config map".to_string(),
                )));
            }
        };

        // --- 5. Delegate the updated save to the Host ---
        unsafe {
            if let Err(e) = write_cache_file("models.json".to_string(), updated_file_content) {
                return Ok(Json(Types::ErrorMessage(format!(
                    "Failed to update models.json on host: {:?}",
                    e
                ))));
            }
        }

        return Ok(Json(Types::Message(
            "Model registered and appended successfully on host".to_string(),
        )));
    }

    Ok(Json(Types::ErrorMessage("Incorrect datatype".to_string())))
}

#[plugin_fn]
pub fn remove_model(Json(payload): Json<Types>) -> FnResult<Json<Types>> {
    // 1. Extract the target model name from the incoming message payload
    if let Types::Message(model_to_remove) = payload {
        // 2. Read the existing models database from host cache
        let mut current_models: BTreeMap<String, ModelEntry> = unsafe {
            match read_cache_file("models.json".to_string()) {
                Ok(existing_content) => serde_json::from_str(&existing_content).unwrap_or_default(),
                Err(_) => {
                    return Ok(Json(Types::ErrorMessage(
                        "No models database file found to remove from".to_string(),
                    )));
                }
            }
        };

        // 3. Attempt to remove the key from the dictionary map
        if current_models.remove(&model_to_remove).is_none() {
            return Ok(Json(Types::ErrorMessage(format!(
                "Model '{}' not found in models.json",
                model_to_remove
            ))));
        }

        // 4. Reserialize the cleaned-up dictionary mapping
        let updated_file_content = match serde_json::to_string_pretty(&current_models) {
            Ok(json) => json,
            Err(_) => {
                return Ok(Json(Types::ErrorMessage(
                    "Failed to serialize updated models mapping".to_string(),
                )));
            }
        };

        // 5. Save the updated list back to the host system disk
        unsafe {
            if let Err(e) = write_cache_file("models.json".to_string(), updated_file_content) {
                return Ok(Json(Types::ErrorMessage(format!(
                    "Failed to update models.json on host storage: {:?}",
                    e
                ))));
            }
        }

        return Ok(Json(Types::Message(format!(
            "Model '{}' removed successfully from host configuration",
            model_to_remove
        ))));
    }

    Ok(Json(Types::ErrorMessage(
        "Incorrect datatype (Expected Types::Message with model name)".to_string(),
    )))
}

#[plugin_fn]
pub fn get_model(Json(payload): Json<Types>) -> FnResult<Json<Types>> {
    // 1. Extract the requested model name from the input message payload
    if let Types::Message(model_name) = payload {
        // 2. Read the models database file from the host cache storage
        let current_models: BTreeMap<String, ModelEntry> = unsafe {
            match read_cache_file("models.json".to_string()) {
                Ok(existing_content) => serde_json::from_str(&existing_content).unwrap_or_default(),
                Err(_) => {
                    return Ok(Json(Types::ErrorMessage(
                        "No models database file found on host".to_string(),
                    )));
                }
            }
        };

        // 3. Look up the specific model entry inside our map
        if let Some(entry) = current_models.get(&model_name) {
            // 4. Convert our ModelEntry directly into a serde_json::Value
            match serde_json::to_value(entry) {
                Ok(json_value) => {
                    // Return it wrapped safely inside Types::Custom
                    return Ok(Json(Types::Custom(json_value)));
                }
                Err(_) => {
                    return Ok(Json(Types::ErrorMessage(
                        "Failed to serialize entry data structure into Custom value".to_string(),
                    )));
                }
            }
        } else {
            return Ok(Json(Types::ErrorMessage(format!(
                "Model '{}' does not exist in host registry",
                model_name
            ))));
        }
    }

    Ok(Json(Types::ErrorMessage(
        "Incorrect datatype (Expected Types::Message containing model name)".to_string(),
    )))
}

#[plugin_fn]
pub fn list_models(Json(_payload): Json<Types>) -> FnResult<Json<Types>> {
    // 1. Read the models database file from host cache storage
    let current_models: BTreeMap<String, ModelEntry> = unsafe {
        match read_cache_file("models.json".to_string()) {
            Ok(existing_content) => serde_json::from_str(&existing_content).unwrap_or_default(),
            Err(_) => BTreeMap::new(),
        }
    };

    // 2. Collect model names (keys of the BTreeMap)
    let model_names: Vec<String> = current_models.keys().cloned().collect();

    // 3. Convert vector to serde_json::Value and return in Types::Custom
    match serde_json::to_value(model_names) {
        Ok(json_value) => Ok(Json(Types::Custom(json_value))),
        Err(_) => Ok(Json(Types::ErrorMessage(
            "Failed to serialize model list into Custom value".to_string(),
        ))),
    }
}
