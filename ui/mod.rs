use sipa_plugin_sdk::{FieldValue, PluginRequest, PluginUiDefinition, ValueMap};

use serde_json::json;
use sipa_plugin_sdk::ui::{EditorState, EditorUpdate, InteractiveEditor, editor_rows};

/// Returns the Slint UI package owned by the MCP plugin.
pub fn ui_definition() -> PluginUiDefinition {
    PluginUiDefinition::slint("sipa.mcp", "McpPluginView", include_str!("mcp_view.slint"))
        .with_interactive_editor(InteractiveEditor {
            assets: [
            ("icons/plus.svg".into(), include_str!("icons/plus.svg").into()),
            ("icons/save.svg".into(), include_str!("icons/save.svg").into()),
            ("icons/send.svg".into(), include_str!("icons/send.svg").into()),
            ("icons/trash.svg".into(), include_str!("icons/trash.svg").into()),
            ].into(),
            display_order: 3,
            details_label: "Details".into(),
            count_details: false,
            dump_note: "Plugin metadata · Reserialized JSON result".into(),
        })
}

pub(crate) fn update_editor(update: EditorUpdate) -> Result<EditorState, sipa_plugin_sdk::PluginError> {
    let mut state = update.resolve(McpTabState::from_plugin_request)?;
    if let Some(event) = update.event {
        match event.name.as_str() {
            "command-changed" => state.command = event.text(0),
            "server-uri-changed" => state.server_uri = event.text(0),
            "args-changed" => state.args = event.text(0),
            "cwd-changed" => state.cwd = event.text(0),
            "param-name-changed" => state.param_name = event.text(0),
            "resource-uri-changed" => state.resource_uri = event.text(0),
            "arguments-json-changed" => state.arguments_json = event.text(0),
            "transport-changed" => state.set_transport_index(event.index()),
            "operation-changed" => state.set_operation_index(event.index()),
            "add-env-var" | "update-env-key" | "update-env-value" | "remove-env-var" => event.edit_pairs(&mut state.env),
            _ => {}
        }
    }
    let properties = json!({
        "command": state.command,
        "server-uri": state.server_uri,
        "args": state.args,
        "cwd": state.cwd,
        "param-name": state.param_name,
        "resource-uri": state.resource_uri,
        "arguments-json": state.arguments_json,
        "operation-index": state.operation_index(),
        "transport-index": state.transport_index(),
        "env-vars": editor_rows(&state.env),
    });
    EditorState::new(state.to_plugin_request(), state, properties)
}

pub const MCP_OPERATIONS: &[&str] = &[
    "server_info",
    "list_tools",
    "call_tool",
    "list_resources",
    "read_resource",
    "list_prompts",
    "get_prompt",
];

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct McpTabState {
    pub operation_id: String,
    pub transport: String, // "stdio" | "http"
    pub command: String,
    pub server_uri: String,
    pub args: String,
    pub env: Vec<(String, String)>,
    pub cwd: String,
    pub param_name: String,
    pub resource_uri: String,
    pub arguments_json: String,
}

impl Default for McpTabState {
    fn default() -> Self {
        Self {
            operation_id: "server_info".into(),
            transport: "stdio".into(),
            command: String::new(),
            server_uri: String::new(),
            args: String::new(),
            env: Vec::new(),
            cwd: String::new(),
            param_name: String::new(),
            resource_uri: String::new(),
            arguments_json: String::new(),
        }
    }
}

impl McpTabState {
    pub fn from_plugin_request(request: &PluginRequest) -> Self {
        let text = |map: &ValueMap, key: &str| {
            map.get(key)
                .and_then(FieldValue::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let pairs = |map: &ValueMap, key: &str| {
            map.get(key)
                .and_then(FieldValue::as_key_values)
                .map(ToOwned::to_owned)
                .unwrap_or_default()
        };

        let operation_id = if MCP_OPERATIONS.contains(&request.operation_id.as_str()) {
            request.operation_id.clone()
        } else {
            "server_info".into()
        };

        let raw_transport = text(&request.connection, "transport");
        let transport = if raw_transport.eq_ignore_ascii_case("http")
            || raw_transport.eq_ignore_ascii_case("streamable_http")
        {
            "http".into()
        } else {
            "stdio".into()
        };

        let arguments_json = match request.params.get("arguments") {
            Some(FieldValue::Json(value)) => value.to_string(),
            Some(FieldValue::Text(text)) => text.clone(),
            _ => String::new(),
        };

        Self {
            operation_id,
            transport,
            command: text(&request.connection, "command"),
            server_uri: text(&request.connection, "uri"),
            args: text(&request.connection, "args"),
            env: pairs(&request.connection, "env"),
            cwd: text(&request.connection, "cwd"),
            param_name: text(&request.params, "name"),
            resource_uri: text(&request.params, "uri"),
            arguments_json,
        }
    }

    pub fn to_plugin_request(&self) -> PluginRequest {
        let mut request = PluginRequest::new(self.operation_id.clone());
        request
            .connection
            .insert("transport".into(), FieldValue::Text(self.transport.clone()));
        request
            .connection
            .insert("command".into(), FieldValue::Text(self.command.clone()));
        request
            .connection
            .insert("args".into(), FieldValue::Text(self.args.clone()));
        request
            .connection
            .insert("env".into(), FieldValue::KeyValues(self.env.clone()));
        request
            .connection
            .insert("cwd".into(), FieldValue::Text(self.cwd.clone()));
        request
            .connection
            .insert("uri".into(), FieldValue::Text(self.server_uri.clone()));

        match self.operation_id.as_str() {
            "call_tool" | "get_prompt" => {
                request
                    .params
                    .insert("name".into(), FieldValue::Text(self.param_name.clone()));
                request.params.insert(
                    "arguments".into(),
                    FieldValue::Text(self.arguments_json.clone()),
                );
            }
            "read_resource" => {
                request
                    .params
                    .insert("uri".into(), FieldValue::Text(self.resource_uri.clone()));
            }
            _ => {}
        }

        request
    }

    pub fn transport_index(&self) -> usize {
        if self.transport == "http" { 1 } else { 0 }
    }

    pub fn set_transport_index(&mut self, index: usize) {
        self.transport = if index == 1 {
            "http".into()
        } else {
            "stdio".into()
        };
    }

    pub fn operation_index(&self) -> usize {
        MCP_OPERATIONS
            .iter()
            .position(|op| *op == self.operation_id)
            .unwrap_or(0)
    }

    pub fn set_operation_index(&mut self, index: usize) {
        if let Some(op) = MCP_OPERATIONS.get(index) {
            self.operation_id = (*op).to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_tab_state_round_trips_stdio_and_http_operations() {
        let mut state = McpTabState {
            operation_id: "call_tool".into(),
            transport: "stdio".into(),
            command: "npx".into(),
            server_uri: "http://localhost:8000/mcp".into(),
            args: "-y @modelcontextprotocol/server-everything".into(),
            env: vec![("API_KEY".into(), "123".into())],
            cwd: "/tmp".into(),
            param_name: "echo".into(),
            resource_uri: "file:///a.txt".into(),
            arguments_json: "{\"message\":\"hi\"}".into(),
        };

        let req = state.to_plugin_request();
        let restored = McpTabState::from_plugin_request(&req);
        assert_eq!(restored.operation_id, "call_tool");
        assert_eq!(restored.transport, "stdio");
        assert_eq!(restored.command, "npx");
        assert_eq!(restored.args, "-y @modelcontextprotocol/server-everything");
        assert_eq!(restored.env, vec![("API_KEY".into(), "123".into())]);
        assert_eq!(restored.cwd, "/tmp");
        assert_eq!(restored.param_name, "echo");
        assert_eq!(restored.arguments_json, "{\"message\":\"hi\"}");

        state.set_transport_index(1);
        state.set_operation_index(4); // read_resource
        let http_req = state.to_plugin_request();
        assert_eq!(http_req.operation_id, "read_resource");
        assert_eq!(http_req.connection["transport"].as_str(), Some("http"));
        assert_eq!(
            http_req.connection["uri"].as_str(),
            Some("http://localhost:8000/mcp")
        );
        assert_eq!(http_req.params["uri"].as_str(), Some("file:///a.txt"));
    }

    #[test]
    fn ui_definition_exports_mcp_view() {
        let def = ui_definition();
        assert_eq!(def.plugin_id, "sipa.mcp");
        assert_eq!(def.component_name(), "McpPluginView");
        assert!(def.slint_source().contains("export component McpPluginView"));
    }
}
