use crate::{McpConfig, RemoteServer, ServerEntry, StdioServer};
use chryzantema_error::ChryzantemaError;
use chryzantema_proto::{EventDescription, PetalMetadata, PropertyDescription};
use rmcp::model::{ContentBlock, Tool};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::Path;

pub async fn fetch_mcp_servers<P: AsRef<Path>>(
    mcp_config_filepath: P,
) -> Result<HashMap<String, ServerEntry>, ChryzantemaError> {
    let raw_json = match tokio::fs::read_to_string(&mcp_config_filepath).await {
        Ok(content) => content,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            if let Some(parent) = mcp_config_filepath.as_ref().parent() {
                if !parent.as_os_str().is_empty() {
                    tokio::fs::create_dir_all(parent).await?;
                }
            }
            tokio::fs::File::create(&mcp_config_filepath).await?;
            return Ok(HashMap::new());
        }
        Err(err) => return Err(err.into()),
    };

    if raw_json.trim().is_empty() {
        return Ok(HashMap::new());
    }

    let mut config: McpConfig = serde_json::from_str(&raw_json).map_err(|e| {
        ChryzantemaError::Custom(format!(
            "Failed to deserialize MCP config json file; Error: {e}; File name: {:?}; File content: {}",
            mcp_config_filepath.as_ref(),
            &raw_json,
        ))
    })?;

    resolve_servers_env(&mut config.mcp_servers)?;
    Ok(config.mcp_servers)
}

pub fn resolve_servers_env(
    servers: &mut HashMap<String, ServerEntry>,
) -> Result<(), ChryzantemaError> {
    servers.retain(|_, entry| match entry {
        ServerEntry::Stdio(s) => !s.disabled,
        ServerEntry::Remote(r) => !r.disabled,
    });

    for (name, entry) in servers.iter_mut() {
        match entry {
            ServerEntry::Stdio(StdioServer {
                command,
                args,
                cwd,
                env,
                ..
            }) => {
                *command = expand_env_vars(command, name, "command")?;
                for arg in args.iter_mut() {
                    *arg = expand_env_vars(arg, name, "args")?;
                }
                if let Some(dir) = cwd.as_mut() {
                    *dir = expand_env_vars(dir, name, "cwd")?;
                }
                for (k, v) in env.iter_mut() {
                    *v = expand_env_vars(v, name, &format!("env.{k}"))?;
                }
            }
            ServerEntry::Remote(RemoteServer { url, headers, .. }) => {
                *url = expand_env_vars(url, name, "url")?;
                for (k, v) in headers.iter_mut() {
                    *v = expand_env_vars(v, name, &format!("headers.{k}"))?;
                }
            }
        }
    }

    Ok(())
}

/// Expands `${VAR}` and `${VAR:-default}` placeholders using process environment variables.
pub fn expand_env_vars(
    input: &str,
    server_name: &str,
    field: &str,
) -> Result<String, ChryzantemaError> {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find('}') else {
            return Err(ChryzantemaError::Custom(format!(
                "Unclosed env placeholder in MCP server '{server_name}' ({field}): {input}"
            )));
        };

        let expr = &after_open[..end];
        let (var_name, default_val) = match expr.split_once(":-") {
            Some((name, fallback)) => (name.trim(), Some(fallback)),
            None => (expr.trim(), None),
        };

        let value = match std::env::var(var_name) {
            Ok(v) if !v.is_empty() => v,
            Ok(_) if default_val.is_some() => default_val.unwrap().to_string(),
            Ok(v) => v,
            Err(_) => match default_val {
                Some(fallback) => fallback.to_string(),
                None => {
                    return Err(ChryzantemaError::Custom(format!(
                        "Missing env var '{var_name}' for MCP server '{server_name}' ({field})"
                    )));
                }
            },
        };

        out.push_str(&value);
        rest = &after_open[end + 1..];
    }

    out.push_str(rest);
    Ok(out)
}

pub fn extract_tool_text(content: &[ContentBlock]) -> String {
    content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text(text_content) => Some(text_content.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn petal_metadata_from_tools(
    petal_name: &str,
    tools: &[Tool],
) -> Result<PetalMetadata, ChryzantemaError> {
    let mut events = HashMap::with_capacity(tools.len());

    for tool in tools {
        let description = tool
            .description
            .as_deref()
            .or(tool.title.as_deref())
            .unwrap_or("")
            .to_string();

        let schema_obj: &Map<String, Value> = &tool.input_schema;
        let properties = extract_properties_map(schema_obj)?;
        let required = extract_string_vec(schema_obj, "required")?;
        let additional_properties = schema_obj
            .get("additionalProperties")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        events.insert(
            tool.name.to_string(),
            EventDescription {
                description,
                properties,
                required,
                additional_properties,
            },
        );
    }

    Ok(PetalMetadata {
        name: petal_name.to_string(),
        events,
    })
}

fn extract_properties_map(
    obj: &Map<String, Value>,
) -> Result<HashMap<String, PropertyDescription>, ChryzantemaError> {
    let mut map = HashMap::new();
    let Some(props_val) = obj.get("properties") else {
        return Ok(map);
    };
    if props_val.is_null() {
        return Ok(map);
    }

    let props_obj = props_val.as_object().ok_or_else(|| {
        ChryzantemaError::Custom("Expected 'properties' in input_schema to be a JSON object".into())
    })?;

    for (prop_name, prop_val) in props_obj {
        map.insert(prop_name.clone(), parse_property_description(prop_val)?);
    }

    Ok(map)
}

fn parse_property_description(val: &Value) -> Result<PropertyDescription, ChryzantemaError> {
    let obj = val.as_object().ok_or_else(|| {
        ChryzantemaError::Custom("Expected property schema to be a JSON object".into())
    })?;

    let type_ = match obj.get("type") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .find(|t| *t != "null")
            .or_else(|| arr.first().and_then(Value::as_str))
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    };

    let description = obj
        .get("description")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let title = obj
        .get("title")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let enum_values = obj.get("enum").and_then(Value::as_array).map(|arr| {
        arr.iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s.clone()),
                other => Some(other.to_string()),
            })
            .collect()
    });

    let items = match obj.get("items") {
        Some(items_val) if !items_val.is_null() => {
            Some(Box::new(parse_property_description(items_val)?))
        }
        _ => None,
    };

    let properties = match obj.get("properties") {
        Some(props_val) if !props_val.is_null() => {
            Some(extract_properties_map(props_val.as_object().ok_or_else(
                || ChryzantemaError::Custom("Expected nested 'properties' to be an object".into()),
            )?)?)
        }
        _ => None,
    };

    let required = obj.get("required").and_then(Value::as_array).map(|arr| {
        arr.iter()
            .filter_map(Value::as_str)
            .map(ToOwned::to_owned)
            .collect()
    });

    let additional_properties = obj.get("additionalProperties").and_then(Value::as_bool);

    let one_of = match obj.get("oneOf") {
        Some(Value::Array(variants)) => {
            let mut parsed = Vec::with_capacity(variants.len());
            for variant in variants {
                parsed.push(parse_property_description(variant)?);
            }
            Some(parsed)
        }
        _ => None,
    };

    let const_value = obj.get("const").cloned();

    Ok(PropertyDescription {
        type_: type_.into(),
        description,
        enum_values,
        items,
        properties,
        required,
        additional_properties,
        one_of,
        title,
        const_value,
    })
}

fn extract_string_vec(
    obj: &Map<String, Value>,
    key: &str,
) -> Result<Vec<String>, ChryzantemaError> {
    let Some(val) = obj.get(key) else {
        return Ok(Vec::new());
    };
    if val.is_null() {
        return Ok(Vec::new());
    }
    let arr = val.as_array().ok_or_else(|| {
        ChryzantemaError::Custom(format!("Expected '{key}' to be an array of strings"))
    })?;

    arr.iter()
        .map(|item| {
            item.as_str()
                .map(ToOwned::to_owned)
                .ok_or_else(|| ChryzantemaError::Custom(format!("Expected string inside '{key}'")))
        })
        .collect()
}
