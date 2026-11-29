//! The model provider trait and its shared types.

pub mod anthropic;

use async_trait::async_trait;

use crate::message::{ContentBlock, Message};
use crate::tool::ToolDef;

/// One request to the model.
#[derive(Debug, Clone)]
pub struct ModelRequest {
    pub system: Option<String>,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolDef>,
    pub max_tokens: u32,
}

/// Why the model stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// The model gave its final answer for this turn.
    EndTurn,
    /// The model wants the harness to run tools.
    ToolUse,
    /// The model hit `max_tokens`.
    MaxTokens,
    /// The provider declined the request.
    Refusal,
    /// Any other reason, as the provider names it.
    Other(String),
}

/// Token counts for one response.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// The complete response to one request.
#[derive(Debug, Clone)]
pub struct ModelResponse {
    pub content: Vec<ContentBlock>,
    pub stop_reason: StopReason,
    pub usage: Usage,
}

/// An event that arrives while the response streams.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    /// More text for the answer.
    TextDelta(String),
}

/// A provider failure.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("missing configuration: {0}")]
    Config(String),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("API error {status}: {body}")]
    Api { status: u16, body: String },
    #[error("bad response from the provider: {0}")]
    Protocol(String),
}

/// Sends messages and tool definitions to a model, and returns its text and
/// tool calls. A provider streams the response: it calls `on_event` for each
/// event, then returns the complete response.
#[async_trait]
pub trait ModelProvider: Send + Sync {
    async fn send(
        &self,
        request: &ModelRequest,
        on_event: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<ModelResponse, ProviderError>;
}
