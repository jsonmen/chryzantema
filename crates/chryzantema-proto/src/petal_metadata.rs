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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum SchemaType {
    Single(String),
    Array(Vec<String>),
}
impl From<String> for SchemaType {
    fn from(value: String) -> Self {
        Self::Single(value)
    }
}
impl From<&str> for SchemaType {
    fn from(value: &str) -> Self {
        Self::Single(value.to_string())
    }
}

impl SchemaType {
    pub fn is_empty(&self) -> bool {
        match self {
            SchemaType::Single(s) => s.trim().is_empty(),
            SchemaType::Array(v) => v.is_empty(),
        }
    }
}

impl Default for SchemaType {
    fn default() -> Self {
        SchemaType::Single(String::new())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PropertyDescription {
    #[serde(rename = "type", skip_serializing_if = "SchemaType::is_empty", default)]
    pub type_: SchemaType,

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
    pub fn get_all_tool_definitions(
        &self,
        petal_name: &str,
        petal_event_delimiter: &str,
    ) -> Vec<ToolDefinition> {
        self.events
            .iter()
            .map(|(tool_name, event)| ToolDefinition {
                type_: "function".to_string(),
                function: FunctionDefinition {
                    name: format!("{}{}{}", petal_name, petal_event_delimiter, tool_name),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    #[test]
    fn test_petal_metadata_serialization() {
        // ── Build a realistic PetalMetadata ──────────────────────────────
        let mut properties = HashMap::new();

        // Simple string
        properties.insert(
            "location".into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some("The city name, e.g. San Francisco".into()),
                ..Default::default()
            },
        );

        // Enum
        properties.insert(
            "unit".into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some("Temperature unit".into()),
                enum_values: Some(vec!["celsius".into(), "fahrenheit".into()]),
                ..Default::default()
            },
        );

        // Array of strings
        properties.insert(
            "tags".into(),
            PropertyDescription {
                type_: "array".into(),
                description: Some("Optional tags".into()),
                items: Some(Box::new(PropertyDescription {
                    type_: "string".into(),
                    description: Some("A single tag".into()),
                    ..Default::default()
                })),
                ..Default::default()
            },
        );

        // Nested object
        let mut address_props = HashMap::new();
        address_props.insert(
            "street".into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some("Street name".into()),
                ..Default::default()
            },
        );
        address_props.insert(
            "zip".into(),
            PropertyDescription {
                type_: "string".into(),
                description: Some("Postal code".into()),
                ..Default::default()
            },
        );

        properties.insert(
            "address".into(),
            PropertyDescription {
                type_: "object".into(),
                description: Some("Optional address".into()),
                properties: Some(address_props),
                required: Some(vec!["street".into()]),
                additional_properties: Some(false),
                ..Default::default()
            },
        );

        let event = EventDescription {
            description: "Gets the current temperature for a given location.".into(),
            properties,
            required: vec!["location".into()],
            additional_properties: false,
        };

        let mut events = HashMap::new();
        events.insert("get_current_temperature".into(), event);

        let meta = PetalMetadata {
            name: "weather_tools".into(),
            events,
        };

        // ── Serialize ────────────────────────────────────────────────────
        let serialized = serde_json::to_value(&meta).expect("serialization failed");

        // Must be an array
        assert!(
            serialized.is_array(),
            "PetalMetadata must serialize to an array"
        );
        let tools = serialized.as_array().unwrap();
        assert_eq!(tools.len(), 1);

        let tool = &tools[0];

        // Outer shape
        assert_eq!(tool["type"], "function");
        assert!(tool.get("function").is_some());

        let function = &tool["function"];
        assert_eq!(function["name"], "get_current_temperature");
        assert_eq!(
            function["description"],
            "Gets the current temperature for a given location."
        );

        let params = &function["parameters"];
        assert_eq!(params["type"], "object");
        assert_eq!(params["additionalProperties"], false);
        assert_eq!(params["required"], json!(["location"]));

        let props = &params["properties"];

        // location
        assert_eq!(props["location"]["type"], "string");
        assert_eq!(
            props["location"]["description"],
            "The city name, e.g. San Francisco"
        );

        // unit (enum)
        assert_eq!(props["unit"]["type"], "string");
        assert_eq!(props["unit"]["enum"], json!(["celsius", "fahrenheit"]));

        // tags (array)
        assert_eq!(props["tags"]["type"], "array");
        assert_eq!(props["tags"]["items"]["type"], "string");
        assert_eq!(props["tags"]["items"]["description"], "A single tag");

        // address (nested object)
        assert_eq!(props["address"]["type"], "object");
        assert_eq!(props["address"]["required"], json!(["street"]));
        assert_eq!(props["address"]["additionalProperties"], false);
        assert_eq!(props["address"]["properties"]["street"]["type"], "string");
        assert_eq!(props["address"]["properties"]["zip"]["type"], "string");

        // ── Round-trip deserialization ───────────────────────────────────
        let restored: PetalMetadata =
            serde_json::from_value(serialized).expect("deserialization failed");

        assert_eq!(restored.events.len(), 1);
        let restored_event = restored.events.get("get_current_temperature").unwrap();

        assert_eq!(
            restored_event.description,
            "Gets the current temperature for a given location."
        );
        assert_eq!(restored_event.required, vec!["location".to_string()]);
        assert!(!restored_event.additional_properties);

        // Check a few properties survived the round-trip
        let loc = restored_event.properties.get("location").unwrap();
        assert_eq!(loc.type_, "string".into());
        assert_eq!(
            loc.description.as_deref(),
            Some("The city name, e.g. San Francisco")
        );

        let unit = restored_event.properties.get("unit").unwrap();
        assert_eq!(
            unit.enum_values.as_ref().unwrap(),
            &vec!["celsius".to_string(), "fahrenheit".to_string()]
        );

        let tags = restored_event.properties.get("tags").unwrap();
        assert_eq!(tags.type_, "array".into());
        assert!(tags.items.is_some());
        assert_eq!(tags.items.as_ref().unwrap().type_, "string".into());

        let addr = restored_event.properties.get("address").unwrap();
        assert_eq!(addr.type_, "object".into());
        assert!(addr.properties.is_some());
        assert_eq!(addr.required.as_ref().unwrap(), &vec!["street".to_string()]);
    }

    #[test]
    fn test_empty_events() {
        let meta = PetalMetadata {
            name: "empty".into(),
            events: HashMap::new(),
        };

        let serialized = serde_json::to_value(&meta).unwrap();
        assert_eq!(serialized, json!([]));

        let restored: PetalMetadata = serde_json::from_value(serialized).unwrap();
        assert!(restored.events.is_empty());
    }
    #[test]
    fn test_get_tool_definition() {
        let mut events = HashMap::new();
        events.insert(
            "my_tool".into(),
            EventDescription {
                description: "Does things".into(),
                properties: HashMap::new(),
                required: vec![],
                additional_properties: true,
            },
        );
        let meta = PetalMetadata {
            name: "p".into(),
            events,
        };

        let tool = meta.get_tool_definition("my_tool").expect("should exist");
        assert_eq!(tool.type_, "function");
        assert_eq!(tool.function.name, "my_tool");
        assert_eq!(tool.function.description, "Does things");
        assert_eq!(tool.function.parameters.type_, "object");
        assert!(tool.function.parameters.additional_properties);

        assert!(meta.get_tool_definition("nope").is_none());
    }

    #[test]
    fn test_get_all_tool_definitions_prefixes_names() {
        let mut events = HashMap::new();
        for name in ["a", "b"] {
            events.insert(
                name.to_string(),
                EventDescription {
                    description: format!("desc {}", name),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );
        }
        let meta = PetalMetadata {
            name: "x".into(),
            events,
        };

        let all = meta.get_all_tool_definitions("petal", "--");
        assert_eq!(all.len(), 2);
        let mut names: Vec<_> = all.iter().map(|t| t.function.name.clone()).collect();
        names.sort();
        assert_eq!(names, vec!["petal--a", "petal--b"]);
        assert!(all.iter().all(|t| t.type_ == "function"));
        assert!(all.iter().all(|t| t.function.parameters.type_ == "object"));
    }

    #[test]
    fn test_one_of_title_const_round_trip() {
        let mut properties = HashMap::new();
        properties.insert(
            "pet".into(),
            PropertyDescription {
                title: Some("Pet".into()),
                one_of: Some(vec![
                    PropertyDescription {
                        type_: "string".into(),
                        ..Default::default()
                    },
                    PropertyDescription {
                        type_: "integer".into(),
                        ..Default::default()
                    },
                ]),
                ..Default::default()
            },
        );
        properties.insert(
            "kind".into(),
            PropertyDescription {
                type_: "string".into(),
                const_value: Some(json!("cat")),
                ..Default::default()
            },
        );

        let mut events = HashMap::new();
        events.insert(
            "pet_event".into(),
            EventDescription {
                description: "Pet event".into(),
                properties,
                required: vec![],
                additional_properties: true,
            },
        );
        let meta = PetalMetadata {
            name: "petals".into(),
            events,
        };

        // Serialize
        let serialized = serde_json::to_value(&meta).unwrap();
        let params = &serialized[0]["function"]["parameters"];
        let props = &params["properties"];

        assert_eq!(props["pet"]["title"], "Pet");
        assert!(props["pet"]["oneOf"].is_array());
        assert_eq!(props["pet"]["oneOf"].as_array().unwrap().len(), 2);
        assert_eq!(props["pet"]["oneOf"][0]["type"], "string");
        assert_eq!(props["pet"]["oneOf"][1]["type"], "integer");
        assert_eq!(props["kind"]["const"], "cat");
        assert_eq!(params["additionalProperties"], true);

        // Round-trip
        let restored: PetalMetadata = serde_json::from_value(serialized).unwrap();
        let ev = restored.events.get("pet_event").unwrap();

        let pet = ev.properties.get("pet").unwrap();
        assert_eq!(pet.title.as_deref(), Some("Pet"));
        assert_eq!(pet.one_of.as_ref().unwrap().len(), 2);
        assert_eq!(pet.one_of.as_ref().unwrap()[0].type_, "string".into());
        assert_eq!(pet.one_of.as_ref().unwrap()[1].type_, "integer".into());

        let kind = ev.properties.get("kind").unwrap();
        assert_eq!(kind.const_value, Some(json!("cat")));

        assert!(ev.additional_properties);
    }

    #[test]
    fn test_empty_required_is_skipped_in_serialization() {
        let mut events = HashMap::new();
        events.insert(
            "t".into(),
            EventDescription {
                description: "no required".into(),
                properties: HashMap::new(),
                required: vec![],
                additional_properties: false,
            },
        );
        let meta = PetalMetadata {
            name: "x".into(),
            events,
        };

        let serialized = serde_json::to_value(&meta).unwrap();
        let params = &serialized[0]["function"]["parameters"];

        // Vec::is_empty → skipped
        assert!(
            params.get("required").is_none(),
            "empty required should be omitted"
        );
        // bool with #[serde(default)] always emits
        assert_eq!(params["additionalProperties"], false);
    }

    #[test]
    fn test_property_description_defaults() {
        let p = PropertyDescription::default();
        assert_eq!(p.type_, "".into());
        assert!(p.description.is_none());
        assert!(p.enum_values.is_none());
        assert!(p.items.is_none());
        assert!(p.properties.is_none());
        assert!(p.required.is_none());
        assert!(p.additional_properties.is_none());
        assert!(p.one_of.is_none());
        assert!(p.title.is_none());
        assert!(p.const_value.is_none());
    }

    #[test]
    fn test_name_is_not_preserved_after_round_trip() {
        // Documents current behavior: `name` is not part of the wire format,
        // so a round-trip through serde resets it to an empty string.
        let meta = PetalMetadata {
            name: "my_petal".into(),
            events: HashMap::new(),
        };

        let serialized = serde_json::to_value(&meta).unwrap();
        assert_eq!(serialized, json!([]));

        let restored: PetalMetadata = serde_json::from_value(serialized).unwrap();
        assert_eq!(restored.name, "");
    }

    #[test]
    fn test_multiple_events_serialize_as_set() {
        // HashMap iteration order is non-deterministic, so compare as a set.
        let mut events = HashMap::new();
        for name in ["alpha", "beta", "gamma"] {
            events.insert(
                name.to_string(),
                EventDescription {
                    description: format!("desc {}", name),
                    properties: HashMap::new(),
                    required: vec![],
                    additional_properties: false,
                },
            );
        }
        let meta = PetalMetadata {
            name: "multi".into(),
            events,
        };

        let serialized = serde_json::to_value(&meta).unwrap();
        let tools = serialized.as_array().unwrap();
        assert_eq!(tools.len(), 3);

        let mut names: Vec<String> = tools
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap().to_string())
            .collect();
        names.sort();
        assert_eq!(names, vec!["alpha", "beta", "gamma"]);

        assert!(tools.iter().all(|t| t["type"] == "function"));
    }
}
