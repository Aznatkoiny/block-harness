//! Start a local rmcp server with free tools, and call them with the client.

#[path = "../examples/support/free_server.rs"]
mod free_server;

use bh_core::ToolRouter;
use bh_mcp::McpClient;
use serde_json::json;
use tokio_util::sync::CancellationToken;

async fn start() -> (String, CancellationToken, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let ct = CancellationToken::new();
    let handle = tokio::spawn({
        let ct = ct.clone();
        async move {
            free_server::serve(listener, ct).await.unwrap();
        }
    });
    (format!("http://{addr}/mcp"), ct, handle)
}

#[tokio::test]
async fn lists_and_calls_tools_on_a_local_server() {
    let (url, ct, handle) = start().await;
    let client = McpClient::connect(&url).await.unwrap();

    let mut names: Vec<String> = client.tools().into_iter().map(|t| t.name).collect();
    names.sort();
    assert_eq!(names, ["add", "word_of_the_day"]);
    let add = client
        .tools()
        .into_iter()
        .find(|t| t.name == "add")
        .unwrap();
    assert_eq!(add.description, "Add two whole numbers.");
    assert_eq!(add.input_schema["type"], "object");

    let out = client.call("word_of_the_day", json!({})).await;
    assert!(!out.is_error);
    assert_eq!(out.content, free_server::WORD_OF_THE_DAY);

    let out = client.call("add", json!({"a": 2, "b": 40})).await;
    assert!(!out.is_error, "{}", out.content);
    assert_eq!(out.content, "42");

    let out = client.call("nope", json!({})).await;
    assert!(out.is_error);

    client.close().await;
    ct.cancel();
    handle.await.unwrap();
}

/// A fake model. Step 1: call `word_of_the_day`. Step 2: answer with the
/// tool result that came back.
struct WordModel;

#[async_trait::async_trait]
impl bh_core::ModelProvider for WordModel {
    async fn send(
        &self,
        request: &bh_core::ModelRequest,
        _on_event: &mut (dyn FnMut(bh_core::StreamEvent) + Send),
    ) -> Result<bh_core::ModelResponse, bh_core::ProviderError> {
        use bh_core::{ContentBlock, ModelResponse, StopReason, Usage};
        assert!(request.tools.iter().any(|t| t.name == "word_of_the_day"));
        let last = request.messages.last().unwrap();
        let content = match &last.content[0] {
            ContentBlock::ToolResult { content, .. } => {
                return Ok(ModelResponse {
                    content: vec![ContentBlock::Text {
                        text: format!("The word is {content}."),
                    }],
                    stop_reason: StopReason::EndTurn,
                    usage: Usage::default(),
                });
            }
            _ => vec![ContentBlock::ToolUse {
                id: "call-1".into(),
                name: "word_of_the_day".into(),
                input: json!({}),
            }],
        };
        Ok(ModelResponse {
            content,
            stop_reason: StopReason::ToolUse,
            usage: Usage::default(),
        })
    }
}

#[tokio::test]
async fn the_agent_loop_calls_an_mcp_tool_and_uses_the_result() {
    let (url, ct, handle) = start().await;
    let client = McpClient::connect(&url).await.unwrap();

    let agent = bh_core::Agent::new(&WordModel, &client, bh_core::AgentConfig::default());
    let outcome = agent
        .run("What is the word of the day?", &mut |_| {})
        .await
        .unwrap();
    assert_eq!(
        outcome.answer,
        format!("The word is {}.", free_server::WORD_OF_THE_DAY)
    );
    assert_eq!(outcome.steps, 2);

    client.close().await;
    ct.cancel();
    handle.await.unwrap();
}
