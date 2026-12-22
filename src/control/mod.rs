//! Local control channel shared by the GUI and the `lterm-mcp` bridge.
//!
//! The GUI listens on a Unix socket (`$XDG_RUNTIME_DIR/lterm/control.sock`,
//! mode 0600). External clients send one JSON [`ControlRequest`] per
//! connection and receive one [`ControlResponse`].

pub mod mcp;
pub mod server;
pub mod tools;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// One command sent to the running lterm instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlRequest {
    /// One of the tool names in [`tools`].
    pub method: String,
    #[serde(default)]
    pub params: serde_json::Value,
}

impl ControlRequest {
    pub fn new(method: impl Into<String>, params: serde_json::Value) -> Self {
        Self {
            method: method.into(),
            params,
        }
    }
}

/// Result of a [`ControlRequest`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ControlResponse {
    pub fn ok(result: serde_json::Value) -> Self {
        Self {
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            result: None,
            error: Some(message.into()),
        }
    }
}

/// Path of the control socket (Unix only).
pub fn socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("lterm").join("control.sock")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_roundtrip() {
        let request =
            ControlRequest::new(tools::RUN_COMMAND, serde_json::json!({ "command": "ls" }));
        let json = serde_json::to_string(&request).unwrap();
        let back: ControlRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(back.method, tools::RUN_COMMAND);
        assert_eq!(back.params["command"], "ls");
    }

    #[test]
    fn response_roundtrip() {
        let response = ControlResponse::ok(serde_json::json!({ "index": 1 }));
        let json = serde_json::to_string(&response).unwrap();
        let back: ControlResponse = serde_json::from_str(&json).unwrap();
        assert!(back.ok);
        assert_eq!(back.result.unwrap()["index"], 1);

        let error = ControlResponse::error("boom");
        let json = serde_json::to_string(&error).unwrap();
        let back: ControlResponse = serde_json::from_str(&json).unwrap();
        assert!(!back.ok);
        assert_eq!(back.error.as_deref(), Some("boom"));
    }
}
