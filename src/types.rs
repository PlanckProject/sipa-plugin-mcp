use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Transport configuration for connecting to an MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpTransportConfig {
    /// Spawn a local MCP server process over stdin/stdout.
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: Vec<(String, String)>,
        #[serde(default)]
        cwd: Option<String>,
    },
    /// Connect to a remote MCP server over Streamable HTTP.
    StreamableHttp { uri: String },
}

/// MCP client operations supported by [`super::McpClient`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum McpOperation {
    ServerInfo,
    ListTools,
    CallTool {
        name: String,
        arguments: Option<Map<String, Value>>,
    },
    ListResources,
    ReadResource {
        uri: String,
    },
    ListPrompts,
    GetPrompt {
        name: String,
        arguments: Option<Map<String, Value>>,
    },
}
