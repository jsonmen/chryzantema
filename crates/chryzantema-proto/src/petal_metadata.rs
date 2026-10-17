use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct PetalMetadata {
    pub name: String,
    pub events: HashMap<String, EventDescription>,
}

#[derive(Debug, Clone)]
pub struct EventDescription {
    pub description: String,
    pub properties: HashMap<String, PropertyDescription>,
    pub required: Vec<String>,
    pub additional_properties: bool,
}

/// The recursive schema for a single property (or item of an array).
#[derive(Debug, Clone)]
pub struct PropertyDescription {
    pub type_: String, // "string" | "number" | "integer" | "boolean" | "array" | "object"
    pub description: Option<String>,

    // --- for enums ---
    pub enum_values: Option<Vec<String>>,

    // --- for arrays ---
    pub items: Option<Box<PropertyDescription>>,

    // --- for objects ---
    pub properties: Option<HashMap<String, PropertyDescription>>,
    pub required: Option<Vec<String>>,
    pub additional_properties: Option<bool>,
}
