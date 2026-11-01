use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ────────────────────────────────────────────────
// Data structures
// ────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct PetalMetadata {
    /// Optional overall name (not part of the tool list)
    pub name: String,
    /// event_name → EventDescription (each becomes one tool)
    pub events: HashMap<String, EventDescription>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventDescription {
    pub description: String,
    pub properties: HashMap<String, PropertyDescription>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub required: Vec<String>,
    #[serde(rename = "additionalProperties", default)]
    pub additional_properties: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PropertyDescription {
    #[serde(rename = "type", default)]
    pub type_: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    #[serde(rename = "enum", skip_serializing_if = "Option::is_none")]
    pub enum_values: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Box<PropertyDescription>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub properties: Option<HashMap<String, PropertyDescription>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<Vec<String>>,

    #[serde(
        rename = "additionalProperties",
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_properties: Option<bool>,

    #[serde(rename = "oneOf", skip_serializing_if = "Option::is_none")]
    pub one_of: Option<Vec<PropertyDescription>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,

    #[serde(rename = "const", skip_serializing_if = "Option::is_none")]
    pub const_value: Option<serde_json::Value>,
}

// ────────────────────────────────────────────────
// Standard Tool Representation
// ────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    #[serde(rename = "type")]
    pub type_: String, // Always "function"
    pub function: FunctionDefinition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionDefinition {
    pub name: String,
    pub description: String,
    pub parameters: ParametersSchema,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParametersSchema {
    #[serde(rename = "type")]
    pub type_: String, // Always "object"
    pub properties: HashMap<String, PropertyDescription>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub required: Vec<String>,
    #[serde(rename = "additionalProperties", default)]
    pub additional_properties: bool,
}

impl PetalMetadata {
    /// Retrieves a single tool's definition by name.
    pub fn get_tool_definition(&self, tool_name: &str) -> Option<ToolDefinition> {
        self.events.get(tool_name).map(|event| ToolDefinition {
            type_: "function".to_string(),
            function: FunctionDefinition {
                name: tool_name.to_string(),
                description: event.description.clone(),
                parameters: ParametersSchema {
                    type_: "object".to_string(),
                    properties: event.properties.clone(),
                    required: event.required.clone(),
                    additional_properties: event.additional_properties,
                },
            },
        })
    }

    /// Retrieves ALL tools for this petal, prefixing the tool name with `petal_name::`.
    pub fn get_all_tool_definitions(&self, petal_name: &str) -> Vec<ToolDefinition> {
        self.events
            .iter()
            .map(|(tool_name, event)| ToolDefinition {
                type_: "function".to_string(),
                function: FunctionDefinition {
                    name: format!("{}::{}", petal_name, tool_name),
                    description: event.description.clone(),
                    parameters: ParametersSchema {
                        type_: "object".to_string(),
                        properties: event.properties.clone(),
                        required: event.required.clone(),
                        additional_properties: event.additional_properties,
                    },
                },
            })
            .collect()
    }
}

// ────────────────────────────────────────────────
// Serialization / Deserialization of PetalMetadata
// ────────────────────────────────────────────────

impl Serialize for PetalMetadata {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let tools: Vec<ToolDefinition> = self
            .events
            .iter()
            .map(|(name, event)| ToolDefinition {
                type_: "function".to_string(),
                function: FunctionDefinition {
                    name: name.clone(),
                    description: event.description.clone(),
                    parameters: ParametersSchema {
                        type_: "object".to_string(),
                        properties: event.properties.clone(),
                        required: event.required.clone(),
                        additional_properties: event.additional_properties,
                    },
                },
            })
            .collect();

        tools.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PetalMetadata {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let tools: Vec<ToolDefinition> = Vec::deserialize(deserializer)?;

        let mut events = HashMap::new();
        for tool in tools {
            events.insert(
                tool.function.name.clone(),
                EventDescription {
                    description: tool.function.description,
                    properties: tool.function.parameters.properties,
                    required: tool.function.parameters.required,
                    additional_properties: tool.function.parameters.additional_properties,
                },
            );
        }

        Ok(PetalMetadata {
            name: String::new(),
            events,
        })
    }
}
