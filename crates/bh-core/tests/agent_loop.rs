//! Agent loop tests with a fake provider and a fake tool. No network.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use bh_core::{
    Agent, AgentConfig, AgentError, AgentEvent, ContentBlock, ModelProvider, ModelRequest,
    ModelResponse, ProviderError, Role, StopReason, StreamEvent, ToolDef, ToolOutput, ToolRouter,
    Usage,
};
use serde_json::{Value, json};

/// Returns scripted responses in order. Records each request.
struct ScriptedProvider {
    responses: Mutex<VecDeque<ModelResponse>>,
    requests: Mutex<Vec<ModelRequest>>,
}

impl ScriptedProvider {
    fn new(responses: Vec<ModelResponse>) -> Self {
        Self {
            responses: Mutex::new(responses.into()),
            requests: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl ModelProvider for ScriptedProvider {
    async fn send(
        &self,
        request: &ModelRequest,
        on_event: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<ModelResponse, ProviderError> {
        self.requests.lock().unwrap().push(request.clone());
        let resp = self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .expect("no more scripted responses");
        for block in &resp.content {
            if let ContentBlock::Text { text } = block {
                on_event(StreamEvent::TextDelta(text.clone()));
            }
        }
        Ok(resp)
    }
}

/// Always asks for the same tool. It never gives a final answer.
struct LoopingProvider;

#[async_trait]
impl ModelProvider for LoopingProvider {
    async fn send(
        &self,
        _request: &ModelRequest,
        _on_event: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<ModelResponse, ProviderError> {
        Ok(tool_call("again", "echo", json!({"text": "loop"})))
    }
}

/// One tool, `echo`, that returns its `text` input.
#[derive(Default)]
struct EchoTool {
    calls: AtomicUsize,
}

#[async_trait]
impl ToolRouter for EchoTool {
    fn tools(&self) -> Vec<ToolDef> {
        vec![ToolDef {
            name: "echo".into(),
            description: "Returns the text you send.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {"text": {"type": "string"}},
                "required": ["text"]
            }),
        }]
    }

    async fn call(&self, name: &str, input: Value) -> ToolOutput {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match (name, input["text"].as_str()) {
            ("echo", Some(text)) => ToolOutput::ok(text),
            _ => ToolOutput::error("bad call"),
        }
    }
}

fn tool_call(id: &str, name: &str, input: Value) -> ModelResponse {
    ModelResponse {
        content: vec![ContentBlock::ToolUse {
            id: id.into(),
            name: name.into(),
            input,
        }],
        stop_reason: StopReason::ToolUse,
        usage: Usage {
            input_tokens: 5,
            output_tokens: 3,
        },
    }
}

fn answer(text: &str) -> ModelResponse {
    ModelResponse {
        content: vec![ContentBlock::Text { text: text.into() }],
        stop_reason: StopReason::EndTurn,
        usage: Usage {
            input_tokens: 8,
            output_tokens: 2,
        },
    }
}

#[tokio::test]
async fn runs_a_tool_and_returns_the_final_answer() {
    let provider = ScriptedProvider::new(vec![
        tool_call("t1", "echo", json!({"text": "hello"})),
        answer("The tool said hello."),
    ]);
    let tools = EchoTool::default();
    let agent = Agent::new(&provider, &tools, AgentConfig::default());

    let mut events = Vec::new();
    let outcome = agent
        .run("Call echo with hello", &mut |e| events.push(e))
        .await
        .unwrap();

    assert_eq!(outcome.answer, "The tool said hello.");
    assert_eq!(outcome.steps, 2);
    assert_eq!(outcome.usage.input_tokens, 13);
    assert_eq!(tools.calls.load(Ordering::SeqCst), 1);
    assert!(events.contains(&AgentEvent::ToolCall {
        name: "echo".into(),
        input: json!({"text": "hello"}),
    }));
    assert!(events.contains(&AgentEvent::ToolResult {
        name: "echo".into(),
        output: ToolOutput::ok("hello"),
    }));

    // The second request carries the tool result back to the model.
    let requests = provider.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].tools.len(), 1);
    let last = requests[1].messages.last().unwrap();
    assert_eq!(last.role, Role::User);
    assert_eq!(
        last.content,
        vec![ContentBlock::ToolResult {
            tool_use_id: "t1".into(),
            content: "hello".into(),
            is_error: false,
        }]
    );
}

#[tokio::test]
async fn step_limit_stops_a_loop_that_never_ends() {
    let tools = EchoTool::default();
    let config = AgentConfig {
        max_steps: 3,
        ..AgentConfig::default()
    };
    let agent = Agent::new(&LoopingProvider, &tools, config);

    let err = agent.run("loop forever", &mut |_| {}).await.unwrap_err();

    assert!(matches!(err, AgentError::StepLimit { limit: 3 }));
    assert_eq!(tools.calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_tool_error_goes_back_to_the_model() {
    let provider = ScriptedProvider::new(vec![
        tool_call("t1", "missing", json!({})),
        answer("That tool failed."),
    ]);
    let tools = EchoTool::default();
    let agent = Agent::new(&provider, &tools, AgentConfig::default());

    let outcome = agent.run("x", &mut |_| {}).await.unwrap();

    assert_eq!(outcome.answer, "That tool failed.");
    let requests = provider.requests.lock().unwrap();
    assert!(matches!(
        requests[1].messages.last().unwrap().content[0],
        ContentBlock::ToolResult { is_error: true, .. }
    ));
}

#[tokio::test]
async fn a_refusal_is_an_error() {
    let provider = ScriptedProvider::new(vec![ModelResponse {
        content: vec![],
        stop_reason: StopReason::Refusal,
        usage: Usage::default(),
    }]);
    let agent = Agent::new(&provider, &bh_core::NoTools, AgentConfig::default());
    let err = agent.run("x", &mut |_| {}).await.unwrap_err();
    assert!(matches!(err, AgentError::Refused));
}
