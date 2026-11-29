//! The agent loop.
//!
//! 1. Send the conversation to the model.
//! 2. If the model asks for tools, run each one through the router and send
//!    the results back.
//! 3. Stop at a final answer, or when the step limit is reached.

use crate::message::{ContentBlock, Message, Role};
use crate::provider::{ModelProvider, ModelRequest, ProviderError, StopReason, StreamEvent, Usage};
use crate::tool::{ToolOutput, ToolRouter};
use serde_json::Value;

/// Settings for one run.
#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub system: Option<String>,
    /// The most model calls in one run.
    pub max_steps: usize,
    pub max_tokens: u32,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            system: None,
            max_steps: 20,
            max_tokens: 64_000,
        }
    }
}

/// Something that happened during a run. The CLI prints these.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    /// More answer text from the model.
    TextDelta(String),
    /// The model called a tool.
    ToolCall { name: String, input: Value },
    /// A tool returned.
    ToolResult { name: String, output: ToolOutput },
    /// One model call finished.
    StepDone { step: usize },
}

/// The result of a run that finished.
#[derive(Debug, Clone)]
pub struct RunOutcome {
    /// The text of the final answer.
    pub answer: String,
    /// The number of model calls.
    pub steps: usize,
    /// Token counts, added over all steps.
    pub usage: Usage,
    /// The whole conversation.
    pub transcript: Vec<Message>,
}

/// Why a run did not finish.
#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("the run reached the step limit ({limit}) before a final answer")]
    StepLimit { limit: usize },
    #[error("the model declined the request")]
    Refused,
    #[error("the model stopped before a final answer: {0:?}")]
    Stopped(StopReason),
    #[error(transparent)]
    Provider(#[from] ProviderError),
}

/// Runs the loop with one provider and one tool router.
pub struct Agent<'a> {
    provider: &'a dyn ModelProvider,
    tools: &'a dyn ToolRouter,
    config: AgentConfig,
}

impl<'a> Agent<'a> {
    pub fn new(
        provider: &'a dyn ModelProvider,
        tools: &'a dyn ToolRouter,
        config: AgentConfig,
    ) -> Self {
        Self {
            provider,
            tools,
            config,
        }
    }

    /// Run the loop for one prompt. `on_event` gets each event as it happens.
    pub async fn run(
        &self,
        prompt: &str,
        on_event: &mut (dyn FnMut(AgentEvent) + Send),
    ) -> Result<RunOutcome, AgentError> {
        let tool_defs = self.tools.tools();
        let mut messages = vec![Message::user_text(prompt)];
        let mut usage = Usage::default();

        for step in 1..=self.config.max_steps {
            let request = ModelRequest {
                system: self.config.system.clone(),
                messages: messages.clone(),
                tools: tool_defs.clone(),
                max_tokens: self.config.max_tokens,
            };
            let response = self
                .provider
                .send(&request, &mut |ev| match ev {
                    StreamEvent::TextDelta(t) => on_event(AgentEvent::TextDelta(t)),
                })
                .await?;
            usage.input_tokens += response.usage.input_tokens;
            usage.output_tokens += response.usage.output_tokens;
            on_event(AgentEvent::StepDone { step });

            let assistant = Message {
                role: Role::Assistant,
                content: response.content,
            };
            let calls: Vec<(String, String, Value)> = assistant
                .content
                .iter()
                .filter_map(|b| match b {
                    ContentBlock::ToolUse { id, name, input } => {
                        Some((id.clone(), name.clone(), input.clone()))
                    }
                    _ => None,
                })
                .collect();
            messages.push(assistant);

            match response.stop_reason {
                StopReason::ToolUse if !calls.is_empty() => {}
                StopReason::EndTurn if calls.is_empty() => {
                    let answer = messages.last().map(Message::text).unwrap_or_default();
                    return Ok(RunOutcome {
                        answer,
                        steps: step,
                        usage,
                        transcript: messages,
                    });
                }
                StopReason::Refusal => return Err(AgentError::Refused),
                other => return Err(AgentError::Stopped(other)),
            }

            // Run the calls in order. All results go back in one user message.
            let mut results = Vec::with_capacity(calls.len());
            for (id, name, input) in calls {
                on_event(AgentEvent::ToolCall {
                    name: name.clone(),
                    input: input.clone(),
                });
                let output = self.tools.call(&name, input).await;
                on_event(AgentEvent::ToolResult {
                    name,
                    output: output.clone(),
                });
                results.push(ContentBlock::ToolResult {
                    tool_use_id: id,
                    content: output.content,
                    is_error: output.is_error,
                });
            }
            messages.push(Message {
                role: Role::User,
                content: results,
            });
        }

        Err(AgentError::StepLimit {
            limit: self.config.max_steps,
        })
    }
}
