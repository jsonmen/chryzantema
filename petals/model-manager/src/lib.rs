#![recursion_limit = "256"]
use chryzantema_error::PetalError;
use chryzantema_proto::{ModelEntry, ModelMetadata, ModelParameters};
use chryzantema_types::Types;
use extism_pdk::*;
use std::collections::BTreeMap;

#[host_fn]
extern "ExtismHost" {
    fn download_hf_model(repo_path: String, filename: String) -> String;
    fn read_cache_file(filename: String) -> String;
    fn write_cache_file(filename: String, file_content: String) -> String;
}

const MODELS_FILE: &str = "models.json";

#[plugin_fn]
pub fn add_model(payload: Types) -> FnResult<Types> {
    let mut model_payload = match payload {
        Types::Value(value) => serde_json::from_value::<ModelMetadata>(value.clone())
            .map_err(|e| PetalError::payload_de(&value, e)),
        _ => Err(PetalError::incorrect_dt(
            "Types::Value".to_string(),
            format!("Types::{:?}", &payload),
        )),
    }?;

    // 1. Convert Hugging Face meta to LlamaCpp by using the host's downloader
    if let ModelParameters::HuggingFace {
        repo_path,
        filename,
        params,
        tool_settings,
    } = model_payload.params
    {
        let local_path = unsafe { download_hf_model(repo_path.clone(), filename.clone())? };

        if local_path.is_empty() {
            return Err(PetalError::custom(
                "Hugging Face downloader returned an empty path",
            ))?;
        }

        // Transform to plain LlamaCpp metadata while preserving tool_settings
        model_payload.params = ModelParameters::LlamaCpp {
            path: local_path,
            params,
            tool_settings,
        };
    }

    // --- 2. Read the existing models.json map or create a new one ---
    let json_content = unsafe { read_cache_file(MODELS_FILE.to_string())? };
    let mut current_models: BTreeMap<String, ModelEntry> =
        serde_json::from_str(&json_content).map_err(|e| PetalError::json_de(&json_content, e))?;

    // --- 3. Append your new model key and its entries ---
    current_models.insert(
        model_payload.model_name,
        ModelEntry {
            system_prompt: model_payload.system_prompt,
            params: model_payload.params,
        },
    );

    // --- 4. Serialize the entire updated map back to a JSON string ---
    let updated_file_content = serde_json::to_string_pretty(&current_models)
        .map_err(|e| PetalError::json_ser(&current_models, e))?;

    // --- 5. Delegate the updated save to the Host ---
    unsafe {
        let _ = write_cache_file(MODELS_FILE.to_string(), updated_file_content)?;
    }

    Ok(Types::Success)
}

#[plugin_fn]
pub fn remove_model(payload: Types) -> FnResult<Types> {
    // Strings now arrive wrapped in `Types::Value(serde_json::Value::String(_))`.
    let model_to_remove = match payload {
        Types::Value(serde_json::Value::String(m)) => m,
        _ => {
            return Err(PetalError::incorrect_dt(
                "Types::Value(String) (model name)".to_string(),
                format!("Types::{:?}", &payload),
            )
            .into());
        }
    };

    let json_content = unsafe { read_cache_file(MODELS_FILE.to_string())? };
    let mut current_models: BTreeMap<String, ModelEntry> =
        serde_json::from_str(&json_content).map_err(|e| PetalError::json_de(&json_content, e))?;

    if current_models.remove(&model_to_remove).is_none() {
        return Err(PetalError::custom(format!(
            "Model '{}' not found in host registry",
            model_to_remove
        )))?;
    }

    let updated_file_content = serde_json::to_string_pretty(&current_models)
        .map_err(|e| PetalError::json_ser(&current_models, e))?;

    unsafe {
        write_cache_file(MODELS_FILE.to_string(), updated_file_content)?;
    }

    Ok(Types::Success)
}

#[plugin_fn]
pub fn get_model(payload: Types) -> FnResult<Types> {
    let model_name = match payload {
        Types::Value(serde_json::Value::String(m)) => m,
        _ => {
            return Err(PetalError::incorrect_dt(
                "Types::Value(String) (model name)".to_string(),
                format!("Types::{:?}", &payload),
            )
            .into());
        }
    };

    let json_content = unsafe { read_cache_file(MODELS_FILE.to_string())? };
    let mut current_models: BTreeMap<String, ModelEntry> =
        serde_json::from_str(&json_content).map_err(|e| PetalError::json_de(&json_content, e))?;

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

        let json_value =
            serde_json::to_value(&metadata).map_err(|e| PetalError::json_ser(&metadata, e))?;

        Ok(Types::Value(json_value))
    } else {
        Err(PetalError::custom(format!(
            "Model '{}' does not exist in host registry",
            model_name
        )))?
    }
}

#[plugin_fn]
pub fn list_models(_payload: Types) -> FnResult<Types> {
    let json_content = unsafe { read_cache_file(MODELS_FILE.to_string())? };
    let current_models: BTreeMap<String, ModelEntry> =
        serde_json::from_str(&json_content).map_err(|e| PetalError::json_de(&json_content, e))?;

    let model_names: Vec<String> = current_models.keys().cloned().collect();

    let json_value =
        serde_json::to_value(&model_names).map_err(|e| PetalError::json_ser(&model_names, e))?;

    Ok(Types::Value(json_value))
}

#[plugin_fn]
pub fn metadata() -> FnResult<Vec<u8>> {
    let string_list = serde_json::json!({
        "type": "array",
        "items": { "type": "string" }
    });

    let tool_settings_schema = serde_json::json!({
        "type": "object",
        "description": "Tool allow/block list and execution policy settings",
        "properties": {
            "tool_allowlist": string_list,
            "tool_blocklist": string_list,
            "allow_tools": string_list,
            "ask_tools": string_list,
            "deny_tools": string_list
        },
        "additionalProperties": false
    });

    // Shared Llama.cpp sampling & hardware parameters aligned with LlamaParameters
    let llama_params = serde_json::json!({
        "temp": { "type": "number", "description": "Sampling temperature (default: 0.80)" },
        "top_p": { "type": "number", "description": "Top-p (nucleus) sampling (default: 0.95)" },
        "top_k": { "type": "integer", "description": "Top-k sampling (default: 40)" },
        "min_p": { "type": "number", "description": "Min-p sampling (default: 0.05)" },
        "xtc_threshold": { "type": "number", "description": "XTC threshold (default: 0.10)" },
        "xtc_probability": { "type": "number", "description": "XTC probability (default: 0.00)" },
        "presence_penalty": { "type": "number", "description": "Presence penalty (default: 0.00)" },
        "frequency_penalty": { "type": "number", "description": "Frequency penalty (default: 0.00)" },
        "repeat_penalty": { "type": "number", "description": "Repeat penalty (default: 1.00)" },
        "repeat_last_n": { "type": "integer", "description": "Last n tokens to consider for repeat penalty (default: 64)" },
        "dry_multiplier": { "type": "number", "description": "DRY multiplier (default: 0.00)" },
        "dry_base": { "type": "number", "description": "DRY base (default: 1.75)" },
        "dry_allowed_length": { "type": "integer", "description": "DRY allowed length (default: 2)" },
        "micro_stat": { "type": "integer", "description": "Microstat mode (default: 0)" },
        "max_predict": { "type": "integer", "description": "Maximum tokens to predict (-1 = infinite, default: -1)" },
        "stop_strings": { "type": "array", "items": { "type": "string" }, "description": "Stop sequences" },
        "seed": { "type": "integer", "description": "RNG seed (-1 = random, default: -1)" },
        "ignore_eos": { "type": "boolean", "description": "Ignore end-of-sequence token (default: false)" },
        "grammar": { "type": "string", "description": "GBNF grammar string (default: empty)" },
        "chat_template": { "type": "string", "description": "Chat template name (default: \"chatml\")" },
        "tool_call": {
            "description": "Tool calling configuration format or preset name",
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
        "context_size": { "type": "integer", "description": "Context window size (default: 2048)" },
        "flash_attn": { "type": "integer", "description": "Flash attention (-1 = auto, default: -1)" },
        "main_gpu_index": { "type": "integer", "description": "Main GPU index (default: 0)" },
        "number_of_cpu_threads": { "type": "integer", "description": "Number of CPU threads (default: 4)" },
        "batch_size": { "type": "integer", "description": "Logical batch size (default: 2048)" },
        "physical_batch_size": { "type": "integer", "description": "Physical batch size (default: 512)" },
        "mlock": { "type": "boolean", "description": "Force system to keep model in RAM (default: false)" },
        "n_gpu_layers": { "type": "integer", "description": "Number of layers to offload to GPU (-1 = all, default: -1)" },
        "cache_type_k": { "type": "string", "description": "KV cache type for K (default: \"f16\")" }
    });

    let tools = serde_json::json!([
        {
            "type": "function",
            "function": {
                "name": "add_model",
                "description": "Register a new model.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "model_name": { "type": "string", "description": "Unique model identifier" },
                        "system_prompt": { "type": "string", "description": "Default system prompt" },
                        "params": {
                            "description": "Model backend configuration",
                            "oneOf": [
                                {
                                    "type": "object",
                                    "properties": {
                                        "type": { "type": "string", "const": "HuggingFace" },
                                        "repo_path": { "type": "string" },
                                        "filename": { "type": "string" },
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
                                        "tool_settings": tool_settings_schema,
                                        "context_size": llama_params["context_size"],
                                        "flash_attn": llama_params["flash_attn"],
                                        "main_gpu_index": llama_params["main_gpu_index"],
                                        "number_of_cpu_threads": llama_params["number_of_cpu_threads"],
                                        "batch_size": llama_params["batch_size"],
                                        "physical_batch_size": llama_params["physical_batch_size"],
                                        "mlock": llama_params["mlock"],
                                        "n_gpu_layers": llama_params["n_gpu_layers"],
                                        "cache_type_k": llama_params["cache_type_k"]
                                    },
                                    "required": ["type", "repo_path", "filename"],
                                    "additionalProperties": false
                                },
                                {
                                    "type": "object",
                                    "properties": {
                                        "type": { "type": "string", "const": "LlamaCpp" },
                                        "path": { "type": "string" },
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
                                        "tool_settings": tool_settings_schema,
                                        "context_size": llama_params["context_size"],
                                        "flash_attn": llama_params["flash_attn"],
                                        "main_gpu_index": llama_params["main_gpu_index"],
                                        "number_of_cpu_threads": llama_params["number_of_cpu_threads"],
                                        "batch_size": llama_params["batch_size"],
                                        "physical_batch_size": llama_params["physical_batch_size"],
                                        "mlock": llama_params["mlock"],
                                        "n_gpu_layers": llama_params["n_gpu_layers"],
                                        "cache_type_k": llama_params["cache_type_k"]
                                    },
                                    "required": ["type", "path"],
                                    "additionalProperties": false
                                }
                            ]
                        }
                    },
                    "required": ["model_name", "system_prompt", "params"],
                    "additionalProperties": false
                }
            }
        }
    ]);

    let bytes = serde_json::to_vec(&tools).map_err(|e| PetalError::json_ser(&tools, e))?;
    Ok(bytes)
}
