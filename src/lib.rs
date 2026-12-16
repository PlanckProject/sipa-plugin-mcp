pub mod client;
pub mod error;
pub mod plugin;
pub mod types;

#[path = "../ui/mod.rs"]
pub mod ui;

pub use client::McpClient;
pub use error::McpClientError;
pub use plugin::McpPlugin;
pub use types::{McpOperation, McpTransportConfig};
