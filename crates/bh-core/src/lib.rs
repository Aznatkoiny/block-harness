//! Agent loop, model provider trait, and tool router trait.
//!
//! The loop in [`agent`] talks to a model through [`ModelProvider`] and runs
//! tools through [`ToolRouter`]. Both are traits, so tests can use fakes and
//! the harness can add other providers later.

pub mod agent;
pub mod message;
pub mod provider;
pub mod tool;

pub use agent::{Agent, AgentConfig, AgentError, AgentEvent, RunOutcome};
pub use message::{ContentBlock, Message, Role};
pub use provider::{
    ModelProvider, ModelRequest, ModelResponse, ProviderError, StopReason, StreamEvent, Usage,
};
pub use tool::{NoTools, ToolDef, ToolOutput, ToolRouter};
