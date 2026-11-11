#![recursion_limit = "256"]
use chryzantema_proto::{ModelEntry, ModelMetadata, ModelParameters};
use chryzantema_types::Types;
use extism_pdk::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[host_fn]
extern "ExtismHost" {
    fn download_hf_model(repo_path: String, filename: String) -> String;
    fn read_cache_file(filename: String) -> String;
    fn write_cache_file(filename: String, file_content: String);
}

#[plugin_fn]
pub fn add_model(Json(payload): Json<Types>) -> FnResult<Json<Types>> {
    if let Types::Custom(value) = payload {
        // Parse raw payload
        let mut model_payload = match serde_json::from_value::<ModelMetadata>(value) {
            Ok(p) => p,
            Err(_) => return Ok(Json(Types::ErrorMessage("Incorrect payload".to_string()))),
        };

        // 1. Convert Hugging Face meta to LlamaCpp by using the host's downloader
        if let ModelParameters::HuggingFace {
            repo_path,
            filename,
            params,
        } = model_payload.params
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
                        model_payload.params = ModelParameters::LlamaCpp {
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
                    serde_json::from_str(&existing_content)?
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
                params: model_payload.params,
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
        let mut current_models: BTreeMap<String, ModelEntry> = unsafe {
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
        if let Some(entry) = current_models.remove(&model_name) {
            let ModelEntry {
                system_prompt,
                params,
            } = entry;

            let metadata = ModelMetadata {
                model_name,
                system_prompt,
                params,
            };

            match serde_json::to_value(metadata) {
                Ok(json_value) => return Ok(Json(Types::Custom(json_value))),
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

#[plugin_fn]
pub fn metadata() -> FnResult<Vec<u8>> {
    // Shared Llama.cpp sampling & hardware parameters
    let llama_params = serde_json::json!({
        "temp": {
            "type": "number",
            "description": "Sampling temperature (default: 0.80)"
        },
        "top_p": {
            "type": "number",
            "description": "Top-p (nucleus) sampling (default: 0.95)"
        },
        "top_k": {
            "type": "integer",
            "description": "Top-k sampling (default: 40)"
        },
        "min_p": {
            "type": "number",
            "description": "Min-p sampling (default: 0.05)"
        },
        "xtc_threshold": {
            "type": "number",
            "description": "XTC threshold (default: 0.10)"
        },
        "xtc_probability": {
            "type": "number",
            "description": "XTC probability (default: 0.00)"
        },
        "presence_penalty": {
            "type": "number",
            "description": "Presence penalty (default: 0.00)"
        },
        "frequency_penalty": {
            "type": "number",
            "description": "Frequency penalty (default: 0.00)"
        },
        "repeat_penalty": {
            "type": "number",
            "description": "Repeat penalty (default: 1.00)"
        },
        "repeat_last_n": {
            "type": "integer",
            "description": "Last n tokens to consider for repeat penalty (default: 64)"
        },
        "dry_multiplier": {
            "type": "number",
            "description": "DRY multiplier (default: 0.00)"
        },
        "dry_base": {
            "type": "number",
            "description": "DRY base (default: 1.75)"
        },
        "dry_allowed_length": {
            "type": "integer",
            "description": "DRY allowed length (default: 2)"
        },
        "micro_stat": {
            "type": "integer",
            "description": "Microstat mode (default: 0)"
        },
        "max_predict": {
            "type": "integer",
            "description": "Maximum tokens to predict (-1 = infinite, default: -1)"
        },
        "stop_strings": {
            "type": "array",
            "items": { "type": "string" },
            "description": "Stop sequences"
        },
        "seed": {
            "type": "integer",
            "description": "RNG seed (-1 = random, default: -1)"
        },
        "ignore_eos": {
            "type": "boolean",
            "description": "Ignore end-of-sequence token (default: false)"
        },
        "grammar": {
            "type": "string",
            "description": "GBNF grammar string (default: empty)"
        },
        "chat_template": {
            "type": "string",
            "description": "Chat template name (default: \"chatml\")"
        },
        "tool_call": {
            "description": "Tool calling configuration format or preset name (e.g. 'qwenjson', 'mistral', 'python', 'none')",
            "oneOf": [
                {
                    "type": "string",
                    "enum": ["qwenjson", "qwenxmlparams", "mistral", "deepseek", "genericjson", "python", "none"]
                },
                {
                    "type": "object",
                    "properties": {
                        "kind": {
                            "type": "string",
                            "enum": ["QwenJson", "QwenXmlParams", "Mistral", "DeepSeek", "GenericJson", "Python", "None"]
                        },
                        "function_regex": { "type": "string" },
                        "parameter_regex": { "type": "string" }
                    },
                    "additionalProperties": false
                }
            ]
        },
        "tool_allowlist": {
            "type": "array",
            "items": { "type": "string" },
            "description": "Optional list of allowed tool names"
        },
        "tool_blocklist": {
            "type": "array",
            "items": { "type": "string" },
            "description": "Optional list of blocked tool names"
        },
        "context_size": {
            "type": "integer",
            "description": "Context window size (default: 2048)"
        },
        "flash_attn": {
            "type": "integer",
            "description": "Flash attention (-1 = auto, default: -1)"
        },
        "main_gpu_index": {
            "type": "integer",
            "description": "Main GPU index (default: 0)"
        },
        "number_of_cpu_threads": {
            "type": "integer",
            "description": "Number of CPU threads (default: 4)"
        },
        "batch_size": {
            "type": "integer",
            "description": "Logical batch size (default: 2048)"
        },
        "physical_batch_size": {
            "type": "integer",
            "description": "Physical batch size (default: 512)"
        },
        "mlock": {
            "type": "boolean",
            "description": "Force system to keep model in RAM (default: false)"
        },
        "n_gpu_layers": {
            "type": "integer",
            "description": "Number of layers to offload to GPU (-1 = all, default: -1)"
        },
        "cache_type_k": {
            "type": "string",
            "description": "KV cache type for K (default: \"f16\")"
        },
        "cache_type_v": {
            "type": "string",
            "description": "KV cache type for V (default: \"f16\")"
        }
    });

    let tools = serde_json::json!([
        {
            "type": "function",
            "function": {
                "name": "add_model",
                "description": "Register a new model. Supports HuggingFace (will be downloaded), local LlamaCpp, or OpenRouter.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "model_name": {
                            "type": "string",
                            "description": "Unique name that will be used to refer to this model later"
                        },
                        "system_prompt": {
                            "type": "string",
                            "description": "Default system prompt for this model"
                        },
                        "params": {
                            "description": "Model backend configuration. Discriminated by the 'type' field.",
                            "oneOf": [
                                {
                                    "type": "object",
                                    "title": "HuggingFace",
                                    "properties": {
                                        "type": { "type": "string", "const": "HuggingFace" },
                                        "repo_path": {
                                            "type": "string",
                                            "description": "Hugging Face repository (e.g. 'TheBloke/Mistral-7B-Instruct-v0.2-GGUF')"
                                        },
                                        "filename": {
                                            "type": "string",
                                            "description": "Exact filename inside the repo (e.g. 'mistral-7b-instruct-v0.2.Q5_K_M.gguf')"
                                        },
                                        // all LlamaParameters fields
                                        "temp": llama_params["temp"],
                                        "top_p": llama_params["top_p"],
                                        "top_k": llama_params["top_k"],
                                        "min_p": llama_params["min_p"],
                                        "xtc_threshold": llama_params["xtc_threshold"],
                                        "xtc_probability": llama_params["xtc_probability"],
                                        "presence_penalty": llama_params["presence_penalty"],
                                        "frequency_penalty": llama_params["frequency_penalty"],
                                        "repeat_penalty": llama_params["repeat_penalty"],
                                        "repeat_last_n": llama_params["repeat_last_n"],
                                        "dry_multiplier": llama_params["dry_multiplier"],
                                        "dry_base": llama_params["dry_base"],
                                        "dry_allowed_length": llama_params["dry_allowed_length"],
                                        "micro_stat": llama_params["micro_stat"],
                                        "max_predict": llama_params["max_predict"],
                                        "stop_strings": llama_params["stop_strings"],
                                        "seed": llama_params["seed"],
                                        "ignore_eos": llama_params["ignore_eos"],
                                        "grammar": llama_params["grammar"],
                                        "chat_template": llama_params["chat_template"],
                                        "tool_call": llama_params["tool_call"],
                                        "tool_allowlist": llama_params["tool_allowlist"],
                                        "tool_blocklist": llama_params["tool_blocklist"],
                                        "context_size": llama_params["context_size"],
                                        "flash_attn": llama_params["flash_attn"],
                                        "main_gpu_index": llama_params["main_gpu_index"],
                                        "number_of_cpu_threads": llama_params["number_of_cpu_threads"],
                                        "batch_size": llama_params["batch_size"],
                                        "physical_batch_size": llama_params["physical_batch_size"],
                                        "mlock": llama_params["mlock"],
                                        "n_gpu_layers": llama_params["n_gpu_layers"],
                                        "cache_type_k": llama_params["cache_type_k"],
                                        "cache_type_v": llama_params["cache_type_v"]
                                    },
                                    "required": ["type", "repo_path", "filename"],
                                    "additionalProperties": false
                                },
                                {
                                    "type": "object",
                                    "title": "LlamaCpp",
                                    "properties": {
                                        "type": { "type": "string", "const": "LlamaCpp" },
                                        "path": {
                                            "type": "string",
                                            "description": "Local path to the GGUF model file"
                                        },
                                        // all LlamaParameters fields
                                        "temp": llama_params["temp"],
                                        "top_p": llama_params["top_p"],
                                        "top_k": llama_params["top_k"],
                                        "min_p": llama_params["min_p"],
                                        "xtc_threshold": llama_params["xtc_threshold"],
                                        "xtc_probability": llama_params["xtc_probability"],
                                        "presence_penalty": llama_params["presence_penalty"],
                                        "frequency_penalty": llama_params["frequency_penalty"],
                                        "repeat_penalty": llama_params["repeat_penalty"],
                                        "repeat_last_n": llama_params["repeat_last_n"],
                                        "dry_multiplier": llama_params["dry_multiplier"],
                                        "dry_base": llama_params["dry_base"],
                                        "dry_allowed_length": llama_params["dry_allowed_length"],
                                        "micro_stat": llama_params["micro_stat"],
                                        "max_predict": llama_params["max_predict"],
                                        "stop_strings": llama_params["stop_strings"],
                                        "seed": llama_params["seed"],
                                        "ignore_eos": llama_params["ignore_eos"],
                                        "grammar": llama_params["grammar"],
                                        "chat_template": llama_params["chat_template"],
                                        "tool_call": llama_params["tool_call"],
                                        "tool_allowlist": llama_params["tool_allowlist"],
                                        "tool_blocklist": llama_params["tool_blocklist"],
                                        "context_size": llama_params["context_size"],
                                        "flash_attn": llama_params["flash_attn"],
                                        "main_gpu_index": llama_params["main_gpu_index"],
                                        "number_of_cpu_threads": llama_params["number_of_cpu_threads"],
                                        "batch_size": llama_params["batch_size"],
                                        "physical_batch_size": llama_params["physical_batch_size"],
                                        "mlock": llama_params["mlock"],
                                        "n_gpu_layers": llama_params["n_gpu_layers"],
                                        "cache_type_k": llama_params["cache_type_k"],
                                        "cache_type_v": llama_params["cache_type_v"]
                                    },
                                    "required": ["type", "path"],
                                    "additionalProperties": false
                                },
                                {
                                    "type": "object",
                                    "title": "OpenRouter",
                                    "properties": {
                                        "type": { "type": "string", "const": "OpenRouter" },
                                        "api_key": {
                                            "type": "string",
                                            "description": "OpenRouter API key"
                                        },
                                        "model": {
                                            "type": "string",
                                            "description": "Model identifier on OpenRouter (e.g. 'anthropic/claude-3.5-sonnet')"
                                        },
                                        "site_url": {
                                            "type": "string",
                                            "description": "Optional site URL for rankings"
                                        },
                                        "site_title": {
                                            "type": "string",
                                            "description": "Optional site title for rankings"
                                        }
                                    },
                                    "required": ["type", "api_key", "model"],
                                    "additionalProperties": false
                                }
                            ]
                        }
                    },
                    "required": ["model_name", "system_prompt", "params"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "remove_model",
                "description": "Remove a registered model by its name.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "model_name": {
                            "type": "string",
                            "description": "Name of the model to remove"
                        }
                    },
                    "required": ["model_name"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "get_model",
                "description": "Get the full configuration of a registered model.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "model_name": {
                            "type": "string",
                            "description": "Name of the model to retrieve"
                        }
                    },
                    "required": ["model_name"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "list_models",
                "description": "List the names of all currently registered models.",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "required": [],
                    "additionalProperties": false
                }
            }
        }
    ]);

    let bytes = serde_json::to_vec(&tools).unwrap();
    Ok(bytes)
}
