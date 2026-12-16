use std::collections::BTreeMap;
use std::time::Instant;

use sipa_plugin_sdk::{
    ClientPlugin, CodeFormat, FieldSpec, FieldType, FieldValue, FormSchema, KERNEL_API_VERSION,
    OperationKind, OperationSpec, Payload, PluginCapability, PluginCategory, PluginError,
    PluginManifest, PluginRequest, PluginResponse, PluginUiDefinition, SelectOption, ValueMap,
    async_trait,
};

use crate::client::McpClient;
use crate::types::{McpOperation, McpTransportConfig};

/// Built-in / standalone Sipa plugin for Model Context Protocol (MCP) servers.
#[derive(Debug, Clone, Default)]
pub struct McpPlugin {
    client: McpClient,
}

impl McpPlugin {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn client(&self) -> &McpClient {
        &self.client
    }
}

#[async_trait]
impl ClientPlugin for McpPlugin {
    fn ui_definition(&self) -> PluginUiDefinition {
        crate::ui::ui_definition()
    }

    async fn update_editor(
        &self,
        update: sipa_plugin_sdk::ui::EditorUpdate,
    ) -> Result<sipa_plugin_sdk::ui::EditorState, PluginError> {
        crate::ui::update_editor(update)
    }

    fn manifest(&self) -> PluginManifest {
        PluginManifest {
            id: "sipa.mcp".into(),
            name: "MCP Client".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Model Context Protocol (MCP) client supporting stdio and Streamable HTTP transports via rmcp".into(),
            category: PluginCategory::Ai,
            accent_color: "#f59e0b".into(),
            capabilities: vec![
                PluginCapability::RequestResponse,
                PluginCapability::SchemaDiscovery,
            ],
            kernel_api_version: KERNEL_API_VERSION,
            operations: vec![
                OperationSpec {
                    id: "server_info".into(),
                    label: "Server Info".into(),
                    description: "Inspect MCP server capabilities and metadata".into(),
                    kind: OperationKind::RequestResponse,
                    input_schema: FormSchema::default(),
                },
                OperationSpec {
                    id: "list_tools".into(),
                    label: "List Tools".into(),
                    description: "List all tools exposed by the MCP server".into(),
                    kind: OperationKind::RequestResponse,
                    input_schema: FormSchema::default(),
                },
                OperationSpec {
                    id: "call_tool".into(),
                    label: "Call Tool".into(),
                    description: "Invoke an MCP tool with JSON arguments".into(),
                    kind: OperationKind::RequestResponse,
                    input_schema: FormSchema::new(vec![
                        FieldSpec::new("name", "Tool Name", FieldType::Text).required(),
                        FieldSpec::new(
                            "arguments",
                            "Arguments (JSON)",
                            FieldType::CodeEditor {
                                format: CodeFormat::Json,
                            },
                        )
                        .with_placeholder("{}"),
                    ]),
                },
                OperationSpec {
                    id: "list_resources".into(),
                    label: "List Resources".into(),
                    description: "List resources exposed by the MCP server".into(),
                    kind: OperationKind::RequestResponse,
                    input_schema: FormSchema::default(),
                },
                OperationSpec {
                    id: "read_resource".into(),
                    label: "Read Resource".into(),
                    description: "Read a resource by URI".into(),
                    kind: OperationKind::RequestResponse,
                    input_schema: FormSchema::new(vec![
                        FieldSpec::new("uri", "Resource URI", FieldType::Text).required(),
                    ]),
                },
                OperationSpec {
                    id: "list_prompts".into(),
                    label: "List Prompts".into(),
                    description: "List prompt templates exposed by the MCP server".into(),
                    kind: OperationKind::RequestResponse,
                    input_schema: FormSchema::default(),
                },
                OperationSpec {
                    id: "get_prompt".into(),
                    label: "Get Prompt".into(),
                    description: "Render a prompt template with JSON arguments".into(),
                    kind: OperationKind::RequestResponse,
                    input_schema: FormSchema::new(vec![
                        FieldSpec::new("name", "Prompt Name", FieldType::Text).required(),
                        FieldSpec::new(
                            "arguments",
                            "Arguments (JSON)",
                            FieldType::CodeEditor {
                                format: CodeFormat::Json,
                            },
                        )
                        .with_placeholder("{}"),
                    ]),
                },
            ],
        }
    }

    fn connection_schema(&self) -> FormSchema {
        FormSchema::new(vec![
            FieldSpec::new(
                "transport",
                "Transport",
                FieldType::Select {
                    options: vec![
                        SelectOption::new("stdio", "Stdio (Local Process)"),
                        SelectOption::new("http", "Streamable HTTP"),
                    ],
                },
            )
            .required()
            .with_default(FieldValue::Text("stdio".into())),
            FieldSpec::new("command", "Command (stdio)", FieldType::Text)
                .with_placeholder("npx"),
            FieldSpec::new("args", "Arguments (stdio, space-separated)", FieldType::Text)
                .with_placeholder("-y @modelcontextprotocol/server-everything"),
            FieldSpec::new("env", "Environment Variables (stdio)", FieldType::KeyValueList),
            FieldSpec::new("cwd", "Working Directory (stdio)", FieldType::FilePath),
            FieldSpec::new("uri", "Server URI (Streamable HTTP)", FieldType::Text)
                .with_placeholder("http://localhost:8000/mcp"),
        ])
    }

    async fn execute(&self, request: PluginRequest) -> Result<PluginResponse, PluginError> {
        let transport = parse_transport(&request.connection)?;
        let op = parse_operation(&request.operation_id, &request.params)?;

        let started = Instant::now();
        let value = self
            .client
            .execute(&transport, op)
            .await
            .map_err(|err| PluginError::ExecutionFailed(err.to_string()))?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let size_bytes = value.to_string().len();

        let mut metadata = BTreeMap::new();
        metadata.insert("operation".into(), request.operation_id);
        let transport_name = match transport {
            McpTransportConfig::Stdio { .. } => "stdio",
            McpTransportConfig::StreamableHttp { .. } => "Streamable HTTP",
        };
        metadata.insert("transport".into(), transport_name.into());
        for key in ["tools", "prompts", "resources", "contents", "content", "messages"] {
            if let Some(items) = value[key].as_array() {
                metadata.insert(format!("{key} count"), items.len().to_string());
            }
        }
        for (label, pointer) in [
            ("protocol version", "/protocolVersion"),
            ("server", "/serverInfo/name"),
            ("server version", "/serverInfo/version"),
            ("next cursor", "/nextCursor"),
        ] {
            if let Some(text) = value.pointer(pointer).and_then(|v| v.as_str()) {
                metadata.insert(label.into(), text.into());
            }
        }
        if let Some(error) = value["isError"].as_bool() {
            metadata.insert("tool error".into(), error.to_string());
        }

        Ok(PluginResponse {
            status: "OK".into(),
            ok: true,
            metadata,
            payload: Payload::Json(value),
            elapsed_ms,
            size_bytes,
        })
    }
}

fn parse_transport(conn: &ValueMap) -> Result<McpTransportConfig, PluginError> {
    let kind = conn
        .get("transport")
        .and_then(FieldValue::as_str)
        .unwrap_or("stdio");

    match kind.to_ascii_lowercase().as_str() {
        "stdio" => {
            let command = conn
                .get("command")
                .and_then(FieldValue::as_str)
                .ok_or_else(|| PluginError::InvalidInput("missing 'command' for stdio MCP".into()))?
                .to_string();
            let args = conn
                .get("args")
                .and_then(FieldValue::as_str)
                .map(|s| s.split_whitespace().map(str::to_string).collect())
                .unwrap_or_default();
            let env = conn
                .get("env")
                .and_then(FieldValue::as_key_values)
                .map(|kv| {
                    kv.iter()
                        .filter(|(key, _)| !key.trim().is_empty())
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let cwd = conn
                .get("cwd")
                .and_then(FieldValue::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            Ok(McpTransportConfig::Stdio {
                command,
                args,
                env,
                cwd,
            })
        }
        "http" | "streamable_http" => {
            let uri = conn
                .get("uri")
                .and_then(FieldValue::as_str)
                .ok_or_else(|| PluginError::InvalidInput("missing 'uri' for HTTP MCP".into()))?
                .to_string();
            Ok(McpTransportConfig::StreamableHttp { uri })
        }
        other => Err(PluginError::InvalidInput(format!(
            "unsupported MCP transport '{other}'"
        ))),
    }
}

fn parse_operation(op_id: &str, params: &ValueMap) -> Result<McpOperation, PluginError> {
    match op_id {
        "server_info" => Ok(McpOperation::ServerInfo),
        "list_tools" => Ok(McpOperation::ListTools),
        "call_tool" => {
            let name = params
                .get("name")
                .and_then(FieldValue::as_str)
                .ok_or_else(|| PluginError::InvalidInput("missing 'name' for call_tool".into()))?
                .to_string();
            let arguments = parse_json_object(params.get("arguments"))?;
            Ok(McpOperation::CallTool { name, arguments })
        }
        "list_resources" => Ok(McpOperation::ListResources),
        "read_resource" => {
            let uri = params
                .get("uri")
                .and_then(FieldValue::as_str)
                .ok_or_else(|| {
                    PluginError::InvalidInput("missing 'uri' for read_resource".into())
                })?
                .to_string();
            Ok(McpOperation::ReadResource { uri })
        }
        "list_prompts" => Ok(McpOperation::ListPrompts),
        "get_prompt" => {
            let name = params
                .get("name")
                .and_then(FieldValue::as_str)
                .ok_or_else(|| PluginError::InvalidInput("missing 'name' for get_prompt".into()))?
                .to_string();
            let arguments = parse_json_object(params.get("arguments"))?;
            Ok(McpOperation::GetPrompt { name, arguments })
        }
        other => Err(PluginError::UnsupportedOperation(other.to_string())),
    }
}

fn parse_json_object(
    value: Option<&FieldValue>,
) -> Result<Option<serde_json::Map<String, serde_json::Value>>, PluginError> {
    let Some(val) = value else {
        return Ok(None);
    };
    match val {
        FieldValue::Null => Ok(None),
        FieldValue::Json(serde_json::Value::Object(map)) => Ok(Some(map.clone())),
        FieldValue::Text(s) if s.trim().is_empty() => Ok(None),
        FieldValue::Text(s) => match serde_json::from_str::<serde_json::Value>(s) {
            Ok(serde_json::Value::Object(map)) => Ok(Some(map)),
            Ok(_) => Err(PluginError::InvalidInput(
                "arguments must be a JSON object".into(),
            )),
            Err(err) => Err(PluginError::InvalidInput(format!(
                "invalid JSON arguments: {err}"
            ))),
        },
        _ => Err(PluginError::InvalidInput(
            "arguments must be a JSON object".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_environment_rows_are_ignored() {
        let connection = ValueMap::from([
            ("command".into(), FieldValue::Text("server".into())),
            (
                "env".into(),
                FieldValue::KeyValues(vec![
                    (" ".into(), "ignored".into()),
                    ("KEY".into(), "value".into()),
                ]),
            ),
        ]);
        let McpTransportConfig::Stdio { env, .. } = parse_transport(&connection).unwrap()
        else {
            panic!("expected stdio transport");
        };
        assert_eq!(env, vec![("KEY".into(), "value".into())]);
    }
}
