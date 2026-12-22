//! Tool catalogue exposed through MCP.
//!
//! A single source of truth: the MCP bridge advertises these definitions and
//! the GUI matches on the same name constants.

use serde_json::{Value, json};

pub const LIST_TABS: &str = "list_tabs";
pub const NEW_TAB: &str = "new_tab";
pub const CLOSE_TAB: &str = "close_tab";
pub const FOCUS_TAB: &str = "focus_tab";
pub const SEND_TEXT: &str = "send_text";
pub const RUN_COMMAND: &str = "run_command";
pub const READ_SCREEN: &str = "read_screen";
pub const READ_SCROLLBACK: &str = "read_scrollback";

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: Value,
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: LIST_TABS,
            description: "List the open terminal tabs with their index, title, working directory and which one is active.",
            schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        Tool {
            name: NEW_TAB,
            description: "Open a new terminal tab and make it active. Returns its index.",
            schema: json!({
                "type": "object",
                "properties": {
                    "cwd": { "type": "string", "description": "Working directory for the new shell (defaults to the active tab's directory)." },
                    "title": { "type": "string", "description": "Initial tab title." }
                },
                "additionalProperties": false
            }),
        },
        Tool {
            name: CLOSE_TAB,
            description: "Close a terminal tab by index (see list_tabs).",
            schema: json!({
                "type": "object",
                "properties": {
                    "index": { "type": "integer", "description": "Tab index from list_tabs." }
                },
                "required": ["index"],
                "additionalProperties": false
            }),
        },
        Tool {
            name: FOCUS_TAB,
            description: "Make a tab the active (visible) tab.",
            schema: json!({
                "type": "object",
                "properties": {
                    "index": { "type": "integer", "description": "Tab index from list_tabs." }
                },
                "required": ["index"],
                "additionalProperties": false
            }),
        },
        Tool {
            name: SEND_TEXT,
            description: "Type raw text into the shell of a tab without pressing Enter (useful for interactive programs).",
            schema: json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Text to type." },
                    "tab": { "type": "integer", "description": "Tab index (default: active tab)." }
                },
                "required": ["text"],
                "additionalProperties": false
            }),
        },
        Tool {
            name: RUN_COMMAND,
            description: "Run a shell command in a tab (types it and presses Enter). Use read_screen afterwards to see the output.",
            schema: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "Command line to execute." },
                    "tab": { "type": "integer", "description": "Tab index (default: active tab)." }
                },
                "required": ["command"],
                "additionalProperties": false
            }),
        },
        Tool {
            name: READ_SCREEN,
            description: "Read the visible screen of a tab as plain text.",
            schema: json!({
                "type": "object",
                "properties": {
                    "tab": { "type": "integer", "description": "Tab index (default: active tab)." }
                },
                "additionalProperties": false
            }),
        },
        Tool {
            name: READ_SCROLLBACK,
            description: "Read the scrollback history of a tab (oldest lines first).",
            schema: json!({
                "type": "object",
                "properties": {
                    "tab": { "type": "integer", "description": "Tab index (default: active tab)." },
                    "lines": { "type": "integer", "description": "Maximum number of recent lines to return (default 200)." }
                },
                "additionalProperties": false
            }),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn tool_names_are_unique_and_schemas_are_objects() {
        let tools = tools();
        let names: HashSet<_> = tools.iter().map(|tool| tool.name).collect();
        assert_eq!(names.len(), tools.len());
        for tool in tools {
            assert_eq!(tool.schema["type"], "object", "{}", tool.name);
            assert!(!tool.description.is_empty());
        }
    }
}
