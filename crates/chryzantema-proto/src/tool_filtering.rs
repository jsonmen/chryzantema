use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolSettings {
    pub tool_allowlist: Option<Vec<String>>,
    pub tool_blocklist: Option<Vec<String>>,
    pub allow_tools: Option<Vec<String>>,
    pub ask_tools: Option<Vec<String>>,
    pub deny_tools: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolDecision {
    Deny(String),
    Ask(String),
    Allow(String),
}

impl ToolDecision {
    pub fn tool_name(&self) -> &str {
        match self {
            ToolDecision::Deny(name) | ToolDecision::Ask(name) | ToolDecision::Allow(name) => name,
        }
    }
}

/// Checks whether `tool_name` (expected as `"petal_name::tool_name"`) matches a single
/// pattern entry formatted either as `"petal_name"` or `"petal_name::tool_name"`.
pub fn matches_tool_pattern(tool_name: &str, pattern: &str, petal_event_delimiter: &str) -> bool {
    if pattern.contains(petal_event_delimiter) {
        tool_name == pattern
    } else {
        let prefix = format!("{}{}", pattern, petal_event_delimiter);
        tool_name.starts_with(&prefix) || tool_name == pattern
    }
}

/// Checks whether `tool_name` matches any pattern in `tool_list`.
pub fn is_tool_in_list(tool_name: &str, tool_list: &[String], petal_event_delimiter: &str) -> bool {
    tool_list
        .iter()
        .any(|pattern| matches_tool_pattern(tool_name, pattern, petal_event_delimiter))
}

impl ToolSettings {
    /// Step 1 & 2: Initial filtering using `tool_allowlist` and `tool_blocklist`.
    /// - If both are `Some`, `tool_allowlist` takes precedence.
    /// - If both are `None`, all tools are kept as-is.
    pub fn filter_initial_tools(
        &self,
        tools: &[crate::petal_metadata::ToolDefinition],
        petal_event_delimiter: &str,
    ) -> Vec<crate::petal_metadata::ToolDefinition> {
        match (&self.tool_allowlist, &self.tool_blocklist) {
            (Some(allowlist), _) => tools
                .iter()
                .filter(|tool| {
                    is_tool_in_list(&tool.function.name, allowlist, petal_event_delimiter)
                })
                .cloned()
                .collect(),
            (None, Some(blocklist)) => tools
                .iter()
                .filter(|tool| {
                    !is_tool_in_list(&tool.function.name, blocklist, petal_event_delimiter)
                })
                .cloned()
                .collect(),
            (None, None) => tools.to_vec(),
        }
    }

    /// Step 3: Runtime evaluation for a single tool name against a given list.
    pub fn tool_matches(
        &self,
        tool_name: &str,
        list: &Option<Vec<String>>,
        petal_event_delimiter: &str,
    ) -> bool {
        list.as_ref()
            .map(|entries| is_tool_in_list(tool_name, entries, petal_event_delimiter))
            .unwrap_or(false)
    }

    /// Evaluates a single tool name with priority: `Deny > Ask > Allow`.
    pub fn evaluate_tool(&self, tool_name: &str, petal_event_delimiter: &str) -> ToolDecision {
        let name = tool_name.to_string();
        if self.tool_matches(tool_name, &self.deny_tools, petal_event_delimiter) {
            ToolDecision::Deny(name)
        } else if self.tool_matches(tool_name, &self.ask_tools, petal_event_delimiter) {
            ToolDecision::Ask(name)
        } else if self.tool_matches(tool_name, &self.allow_tools, petal_event_delimiter) {
            ToolDecision::Allow(name)
        } else {
            ToolDecision::Allow(name)
        }
    }

    /// Evaluates a slice of tool definitions at runtime.
    pub fn evaluate_tools(
        &self,
        tools: &[crate::petal_metadata::ToolDefinition],
        petal_event_delimiter: &str,
    ) -> Vec<ToolDecision> {
        tools
            .iter()
            .map(|tool| self.evaluate_tool(&tool.function.name, petal_event_delimiter))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::petal_metadata::{FunctionDefinition, ParametersSchema, ToolDefinition};
    use std::collections::HashMap;

    fn make_tool(full_name: &str) -> ToolDefinition {
        ToolDefinition {
            type_: "function".to_string(),
            function: FunctionDefinition {
                name: full_name.to_string(),
                description: String::new(),
                parameters: ParametersSchema {
                    type_: "object".to_string(),
                    properties: HashMap::new(),
                    required: Vec::new(),
                    additional_properties: false,
                },
            },
        }
    }

    #[test]
    fn test_initial_and_runtime_filtering() {
        let delimiter = "--";
        let tools = vec![
            make_tool("fs--read_file"),
            make_tool("fs--delete_file"),
            make_tool("net--http_get"),
        ];

        let settings = ToolSettings {
            // Both defined -> allowlist wins
            tool_allowlist: Some(vec!["fs".to_string(), "net--http_get".to_string()]),
            tool_blocklist: Some(vec!["fs--delete_file".to_string()]),
            // Runtime priority: Deny > Ask > Allow
            allow_tools: Some(vec!["fs".to_string()]),
            ask_tools: Some(vec!["fs--delete_file".to_string()]),
            deny_tools: Some(vec!["fs--delete_file".to_string()]),
        };

        let initial = settings.filter_initial_tools(&tools, delimiter);
        assert_eq!(initial.len(), 3);

        let decisions = settings.evaluate_tools(&initial, delimiter);
        assert_eq!(
            decisions,
            vec![
                ToolDecision::Allow("fs--read_file".to_string()),
                ToolDecision::Deny("fs--delete_file".to_string()), // Denied beats Ask & Allow
                ToolDecision::Allow("net--http_get".to_string()),
            ]
        );
    }
}
