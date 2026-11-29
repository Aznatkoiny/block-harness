//! The tool router trait. The agent loop runs every tool call through it.

use async_trait::async_trait;
use serde_json::Value;

/// A tool that the model can call.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    /// A JSON Schema object for the tool input.
    pub input_schema: Value,
}

/// The result of one tool call, as text for the model.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolOutput {
    pub content: String,
    pub is_error: bool,
}

impl ToolOutput {
    pub fn ok(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
        }
    }

    pub fn error(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
        }
    }
}

/// Lists tools and runs tool calls.
///
/// A failed call returns `ToolOutput::error`, not a Rust error, so that the
/// model sees the failure and can recover.
#[async_trait]
pub trait ToolRouter: Send + Sync {
    /// The tools to offer the model.
    fn tools(&self) -> Vec<ToolDef>;

    /// Run one tool call.
    async fn call(&self, name: &str, input: Value) -> ToolOutput;
}

/// A router with no tools.
pub struct NoTools;

#[async_trait]
impl ToolRouter for NoTools {
    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    async fn call(&self, name: &str, _input: Value) -> ToolOutput {
        ToolOutput::error(format!("unknown tool: {name}"))
    }
}
