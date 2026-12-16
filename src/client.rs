use rmcp::model::{CallToolRequestParams, GetPromptRequestParams, ReadResourceRequestParams};
use rmcp::service::{RoleClient, RunningService, ServiceExt};
use rmcp::transport::{ConfigureCommandExt, StreamableHttpClientTransport, TokioChildProcess};
use serde_json::Value;
use tokio::process::Command;

use crate::error::McpClientError;
use crate::types::{McpOperation, McpTransportConfig};

/// Asynchronous Model Context Protocol (MCP) client built on [`rmcp`].
#[derive(Debug, Clone, Default)]
pub struct McpClient;

impl McpClient {
    pub fn new() -> Self {
        Self
    }

    /// Connects to an MCP server, runs a single [`McpOperation`], and closes the session cleanly.
    pub async fn execute(
        &self,
        transport: &McpTransportConfig,
        operation: McpOperation,
    ) -> Result<Value, McpClientError> {
        let service = self.connect(transport).await?;
        let result = run_operation(&service, operation).await;
        let _ = service.cancel().await;
        result
    }

    async fn connect(
        &self,
        transport: &McpTransportConfig,
    ) -> Result<RunningService<RoleClient, ()>, McpClientError> {
        match transport {
            McpTransportConfig::Stdio {
                command,
                args,
                env,
                cwd,
            } => {
                if command.trim().is_empty() {
                    return Err(McpClientError::InvalidConfig(
                        "stdio command cannot be empty".into(),
                    ));
                }
                let args = args.clone();
                let env = env.clone();
                let cwd = cwd.clone();
                let child_transport = TokioChildProcess::new(Command::new(command).configure(
                    move |cmd| {
                        cmd.args(&args);
                        for (k, v) in &env {
                            cmd.env(k, v);
                        }
                        if let Some(dir) = &cwd {
                            cmd.current_dir(dir);
                        }
                        #[cfg(windows)]
                        {
                            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                            cmd.creation_flags(CREATE_NO_WINDOW);
                        }
                    },
                ))
                .map_err(|err| McpClientError::Transport(err.to_string()))?;

                ().serve(child_transport)
                    .await
                    .map_err(|err| McpClientError::Transport(err.to_string()))
            }
            McpTransportConfig::StreamableHttp { uri } => {
                if uri.trim().is_empty() {
                    return Err(McpClientError::InvalidConfig(
                        "streamable HTTP URI cannot be empty".into(),
                    ));
                }
                let http_transport = StreamableHttpClientTransport::from_uri(uri.as_str());
                ().serve(http_transport)
                    .await
                    .map_err(|err| McpClientError::Transport(err.to_string()))
            }
        }
    }
}

async fn run_operation(
    service: &RunningService<RoleClient, ()>,
    operation: McpOperation,
) -> Result<Value, McpClientError> {
    match operation {
        McpOperation::ServerInfo => serde_json::to_value(service.peer_info())
            .map_err(|err| McpClientError::Serialization(err.to_string())),
        McpOperation::ListTools => {
            let res = service
                .list_tools(Default::default())
                .await
                .map_err(|err| McpClientError::Protocol(err.to_string()))?;
            serde_json::to_value(res).map_err(|err| McpClientError::Serialization(err.to_string()))
        }
        McpOperation::CallTool { name, arguments } => {
            let mut params = CallToolRequestParams::new(name);
            if let Some(args) = arguments {
                params = params.with_arguments(args);
            }
            let res = service
                .call_tool(params)
                .await
                .map_err(|err| McpClientError::Protocol(err.to_string()))?;
            serde_json::to_value(res).map_err(|err| McpClientError::Serialization(err.to_string()))
        }
        McpOperation::ListResources => {
            let res = service
                .list_resources(Default::default())
                .await
                .map_err(|err| McpClientError::Protocol(err.to_string()))?;
            serde_json::to_value(res).map_err(|err| McpClientError::Serialization(err.to_string()))
        }
        McpOperation::ReadResource { uri } => {
            let params = ReadResourceRequestParams::new(uri);
            let res = service
                .read_resource(params)
                .await
                .map_err(|err| McpClientError::Protocol(err.to_string()))?;
            serde_json::to_value(res).map_err(|err| McpClientError::Serialization(err.to_string()))
        }
        McpOperation::ListPrompts => {
            let res = service
                .list_prompts(Default::default())
                .await
                .map_err(|err| McpClientError::Protocol(err.to_string()))?;
            serde_json::to_value(res).map_err(|err| McpClientError::Serialization(err.to_string()))
        }
        McpOperation::GetPrompt { name, arguments } => {
            let mut params = GetPromptRequestParams::new(name);
            if let Some(args) = arguments {
                params = params.with_arguments(args);
            }
            let res = service
                .get_prompt(params)
                .await
                .map_err(|err| McpClientError::Protocol(err.to_string()))?;
            serde_json::to_value(res).map_err(|err| McpClientError::Serialization(err.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{io::AsyncReadExt, net::TcpListener, time::Duration};

    #[tokio::test]
    async fn https_starts_tls_before_sending_mcp_messages() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cfg = McpTransportConfig::StreamableHttp {
            uri: format!("https://{}", listener.local_addr().unwrap()),
        };
        let client = McpClient::new();
        tokio::select! {
            result = client.execute(&cfg, McpOperation::ServerInfo) => {
                panic!("HTTPS ended before the TLS handshake: {result:?}");
            }
            hello = async {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut prefix = [0; 6];
                socket.read_exact(&mut prefix).await.unwrap();
                prefix
            } => {
                // TLS handshake record followed by a ClientHello.
                assert!(matches!(hello, [0x16, 0x03, _, _, _, 0x01]));
            }
            _ = tokio::time::sleep(Duration::from_secs(5)) => panic!("No TLS handshake received"),
        }
    }

    #[tokio::test]
    async fn test_empty_stdio_command_rejected() {
        let client = McpClient::new();
        let cfg = McpTransportConfig::Stdio {
            command: "   ".into(),
            args: vec![],
            env: vec![],
            cwd: None,
        };
        let err = client
            .execute(&cfg, McpOperation::ListTools)
            .await
            .unwrap_err();
        assert!(matches!(err, McpClientError::InvalidConfig(_)));
    }

    #[tokio::test]
    async fn test_empty_http_uri_rejected() {
        let client = McpClient::new();
        let cfg = McpTransportConfig::StreamableHttp { uri: "".into() };
        let err = client
            .execute(&cfg, McpOperation::ListTools)
            .await
            .unwrap_err();
        assert!(matches!(err, McpClientError::InvalidConfig(_)));
    }
}
