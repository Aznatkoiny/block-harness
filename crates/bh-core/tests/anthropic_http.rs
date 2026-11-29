//! The Anthropic provider against a local mock server. No real network.

use bh_core::provider::anthropic::{API_VERSION, AnthropicConfig, AnthropicProvider};
use bh_core::{Agent, AgentConfig, NoTools};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn sse(events: &[Value]) -> String {
    events
        .iter()
        .map(|v| format!("event: {}\ndata: {}\n\n", v["type"].as_str().unwrap(), v))
        .collect()
}

#[tokio::test]
async fn streams_an_answer_from_the_messages_api() {
    let server = MockServer::start().await;
    let body = sse(&[
        json!({"type":"message_start","message":{"usage":{"input_tokens":4}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello!"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2}}),
        json!({"type":"message_stop"}),
    ]);
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "test-key"))
        .and(header("anthropic-version", API_VERSION))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(body),
        )
        .expect(1)
        .mount(&server)
        .await;

    let provider = AnthropicProvider::new(AnthropicConfig {
        api_key: "test-key".into(),
        model: "claude-opus-5-5".into(),
        base_url: server.uri(),
        fallbacks: true,
    })
    .unwrap();
    let agent = Agent::new(&provider, &NoTools, AgentConfig::default());
    let mut streamed = String::new();
    let outcome = agent
        .run("say hello", &mut |e| {
            if let bh_core::AgentEvent::TextDelta(t) = e {
                streamed.push_str(&t);
            }
        })
        .await
        .unwrap();

    assert_eq!(outcome.answer, "Hello!");
    assert_eq!(streamed, "Hello!");

    let sent: Value = server.received_requests().await.unwrap()[0]
        .body_json()
        .unwrap();
    assert_eq!(sent["messages"][0]["content"][0]["text"], "say hello");
    assert_eq!(sent["fallbacks"], "default");
}

#[tokio::test]
async fn an_api_error_is_reported() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_string("{\"error\":\"bad key\"}"))
        .mount(&server)
        .await;
    let provider = AnthropicProvider::new(AnthropicConfig {
        api_key: "bad".into(),
        model: "m".into(),
        base_url: server.uri(),
        fallbacks: false,
    })
    .unwrap();
    let agent = Agent::new(&provider, &NoTools, AgentConfig::default());
    let err = agent.run("x", &mut |_| {}).await.unwrap_err();
    assert!(err.to_string().contains("401"), "{err}");
}
