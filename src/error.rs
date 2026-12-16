use std::fmt;

/// Errors returned by [`super::McpClient`].
#[derive(Debug)]
pub enum McpClientError {
    InvalidConfig(String),
    Transport(String),
    Protocol(String),
    Serialization(String),
    Io(std::io::Error),
}

impl fmt::Display for McpClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid MCP configuration: {msg}"),
            Self::Transport(msg) => write!(f, "MCP transport error: {msg}"),
            Self::Protocol(msg) => write!(f, "MCP protocol error: {msg}"),
            Self::Serialization(msg) => write!(f, "MCP serialization error: {msg}"),
            Self::Io(err) => write!(f, "MCP I/O error: {err}"),
        }
    }
}

impl std::error::Error for McpClientError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for McpClientError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}
