use sipa_plugin_mcp::McpPlugin;

#[tokio::main]
async fn main() -> Result<(), sipa_plugin_sdk::PluginError> {
    sipa_plugin_sdk::serve_stdio(McpPlugin::new()).await
}
