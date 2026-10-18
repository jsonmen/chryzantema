use crate::*;
use serde_json::{Value, json};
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
    assert_eq!(loc.type_, "string");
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
    assert_eq!(tags.type_, "array");
    assert!(tags.items.is_some());
    assert_eq!(tags.items.as_ref().unwrap().type_, "string");

    let addr = restored_event.properties.get("address").unwrap();
    assert_eq!(addr.type_, "object");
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
