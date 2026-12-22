//! Minimal MCP (Model Context Protocol) server over stdio.
//!
//! Speaks JSON-RPC 2.0 on stdin/stdout and forwards tool calls to the running
//! lterm GUI through the control socket. Logs must go to stderr only.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

/// Protocol versions this server understands, newest first.
const SUPPORTED_VERSIONS: [&str; 2] = ["2025-06-18", "2024-11-05"];

pub fn run_stdio() -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(response) = handle_message(trimmed) {
            writeln!(stdout, "{}", serde_json::to_string(&response)?)?;
            stdout.flush()?;
        }
    }
    Ok(())
}

fn handle_message(line: &str) -> Option<Value> {
    let message: Value = match serde_json::from_str(line) {
        Ok(message) => message,
        Err(err) => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("parse error: {err}") }
            }));
        }
    };

    let id = message.get("id").cloned();
    let method = message
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();

    match method {
        "initialize" => {
            let requested = message
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let version = if SUPPORTED_VERSIONS.contains(&requested) {
                requested
            } else {
                SUPPORTED_VERSIONS[0]
            };
            Some(result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "lterm", "version": env!("CARGO_PKG_VERSION") }
                }),
            ))
        }
        "notifications/initialized" => None,
        "ping" => Some(result(id, json!({}))),
        "tools/list" => Some(result(
            id,
            json!({
                "tools": super::tools::tools()
                    .iter()
                    .map(|tool| json!({
                        "name": tool.name,
                        "description": tool.description,
                        "inputSchema": tool.schema
                    }))
                    .collect::<Vec<_>>()
            }),
        )),
        "tools/call" => Some(tool_call(
            id,
            message.get("params").cloned().unwrap_or(Value::Null),
        )),
        _ => id.map(|id| {
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("method not found: {method}") }
            })
        }),
    }
}

fn tool_call(id: Option<Value>, params: Value) -> Value {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    match call_lterm(name, arguments) {
        Ok(value) => result(id, tool_content(&value, false)),
        Err(error) => result(id, tool_content(&Value::String(error), true)),
    }
}

fn tool_content(value: &Value, is_error: bool) -> Value {
    let text = match value {
        Value::String(text) => text.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error
    })
}

fn result(id: Option<Value>, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "result": result })
}

/// Send one request to the GUI and wait for its reply.
#[cfg(unix)]
fn call_lterm(method: &str, params: Value) -> Result<Value, String> {
    use std::os::unix::net::UnixStream;

    use super::{ControlRequest, ControlResponse};

    let path = super::socket_path();
    let mut stream = UnixStream::connect(&path).map_err(|_| {
        format!(
            "lterm is not running (cannot connect to {})",
            path.display()
        )
    })?;

    let request = ControlRequest::new(method, params);
    let mut payload = serde_json::to_string(&request).map_err(|err| err.to_string())?;
    payload.push('\n');
    stream
        .write_all(payload.as_bytes())
        .map_err(|err| err.to_string())?;

    let mut reader = io::BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|err| err.to_string())?;

    let response: ControlResponse = serde_json::from_str(&line).map_err(|err| err.to_string())?;
    if response.ok {
        Ok(response.result.unwrap_or(Value::Null))
    } else {
        Err(response.error.unwrap_or_else(|| "unknown error".to_owned()))
    }
}

#[cfg(not(unix))]
fn call_lterm(_method: &str, _params: Value) -> Result<Value, String> {
    Err("AI control is not supported on this platform yet".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_handshake() {
        let request = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } }
        });
        let response = handle_message(&request.to_string()).unwrap();
        assert_eq!(response["id"], 1);
        assert_eq!(response["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(response["result"]["serverInfo"]["name"], "lterm");
    }

    #[test]
    fn lists_tools() {
        let request = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" });
        let response = handle_message(&request.to_string()).unwrap();
        let tools = response["result"]["tools"].as_array().unwrap();
        assert!(
            tools
                .iter()
                .any(|tool| tool["name"] == super::super::tools::RUN_COMMAND)
        );
    }

    #[test]
    fn unknown_method_is_an_error() {
        let request = json!({ "jsonrpc": "2.0", "id": 3, "method": "nope" });
        let response = handle_message(&request.to_string()).unwrap();
        assert_eq!(response["error"]["code"], -32601);
    }

    #[test]
    fn notifications_get_no_response() {
        let notification = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert!(handle_message(&notification.to_string()).is_none());
    }
}
