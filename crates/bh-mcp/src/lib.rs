//! MCP client for bh, built on `rmcp` (MCP spec 2026-07-28).
//!
//! [`McpClient`] connects to one Streamable HTTP MCP server by URL, lists
//! its tools, and calls them. It implements [`bh_core::ToolRouter`], so the
//! agent loop can offer the server's tools to the model.
//!
//! Auth is not here yet. Milestone M1 adds sign-in.

use async_trait::async_trait;
use bh_core::{ToolDef, ToolOutput, ToolRouter};
use rmcp::model::{CallToolRequestParams, CallToolResult, ClientConfig, ProtocolVersion, Tool};
use rmcp::service::{RoleClient, RunningService};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::{ClientLifecycleMode, ClientServiceExt};
use serde_json::Value;

/// An MCP client failure.
#[derive(Debug, thiserror::Error)]
pub enum McpError {
    #[error("could not connect to the MCP server at {url}: {message}")]
    Connect { url: String, message: String },
    #[error("MCP request failed: {0}")]
    Request(String),
}

/// A connection to one MCP server.
pub struct McpClient {
    url: String,
    service: RunningService<RoleClient, ClientConfig>,
    tools: Vec<Tool>,
}

impl McpClient {
    /// Connect to a Streamable HTTP MCP server and list its tools.
    ///
    /// The client asks for spec version 2026-07-28 first. If the server is
    /// older, it falls back to the 2025-11-25 `initialize` handshake.
    pub async fn connect(url: &str) -> Result<Self, McpError> {
        let transport = StreamableHttpClientTransport::from_config(
            StreamableHttpClientTransportConfig::with_uri(url.to_string()),
        );
        let mut config = ClientConfig::default();
        config.client_info.name = "bh".into();
        config.client_info.version = env!("CARGO_PKG_VERSION").into();
        let service = config
            .serve_with_lifecycle(
                transport,
                ClientLifecycleMode::Auto {
                    preferred_versions: vec![ProtocolVersion::V_2026_07_28],
                    legacy_version: Some(ProtocolVersion::V_2025_11_25),
                },
            )
            .await
            .map_err(|e| McpError::Connect {
                url: url.to_string(),
                message: e.to_string(),
            })?;
        let tools = service
            .list_all_tools()
            .await
            .map_err(|e| McpError::Request(e.to_string()))?;
        Ok(Self {
            url: url.to_string(),
            service,
            tools,
        })
    }

    /// The server URL.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The tools that the server offers, as the server sent them.
    pub fn mcp_tools(&self) -> &[Tool] {
        &self.tools
    }

    /// Call one tool. `arguments` must be a JSON object or null.
    pub async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> Result<CallToolResult, McpError> {
        let mut params = CallToolRequestParams::new(name.to_string());
        match arguments {
            Value::Object(map) => params = params.with_arguments(map),
            Value::Null => {}
            other => {
                return Err(McpError::Request(format!(
                    "tool arguments must be a JSON object, not {other}"
                )));
            }
        }
        self.service
            .call_tool(params)
            .await
            .map_err(|e| McpError::Request(e.to_string()))
    }

    /// Close the connection.
    pub async fn close(self) {
        let _ = self.service.cancel().await;
    }
}

/// Turn an MCP tool into a tool definition for the model.
pub fn tool_def(tool: &Tool) -> ToolDef {
    ToolDef {
        name: tool.name.to_string(),
        description: tool
            .description
            .as_deref()
            .or(tool.title.as_deref())
            .unwrap_or_default()
            .to_string(),
        input_schema: Value::Object((*tool.input_schema).clone()),
    }
}

/// Turn an MCP tool result into text for the model.
///
/// Text blocks are joined. Other blocks, and structured content when there
/// is no text, are sent as JSON.
pub fn tool_output(result: &CallToolResult) -> ToolOutput {
    let mut parts: Vec<String> = result
        .content
        .iter()
        .map(|block| match block.as_text() {
            Some(text) => text.text.clone(),
            None => serde_json::to_string(block).unwrap_or_default(),
        })
        .collect();
    if parts.is_empty()
        && let Some(structured) = &result.structured_content
    {
        parts.push(structured.to_string());
    }
    ToolOutput {
        content: parts.join("\n"),
        is_error: result.is_error.unwrap_or(false),
    }
}

#[async_trait]
impl ToolRouter for McpClient {
    fn tools(&self) -> Vec<ToolDef> {
        self.tools.iter().map(tool_def).collect()
    }

    async fn call(&self, name: &str, input: Value) -> ToolOutput {
        if !self.tools.iter().any(|t| t.name == name) {
            return ToolOutput::error(format!("unknown tool: {name}"));
        }
        match self.call_tool(name, input).await {
            Ok(result) => tool_output(&result),
            Err(e) => ToolOutput::error(e.to_string()),
        }
    }
}
