//! MCP bridge: exposes a running lterm instance to AI clients over stdio.
//!
//! Configure your MCP client to launch `lterm-mcp`, e.g. opencode:
//!
//! ```json
//! { "mcp": { "lterm": { "type": "local", "command": ["lterm-mcp"] } } }
//! ```

fn main() -> std::io::Result<()> {
    lterm::control::mcp::run_stdio()
}
