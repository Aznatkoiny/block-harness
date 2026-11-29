//! The Anthropic Messages API provider, over raw HTTP with streaming (SSE).
//!
//! Anthropic has no official Rust SDK, so this module sends the requests
//! itself. It reads `ANTHROPIC_API_KEY` from the environment.

use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{Map, Value, json};

use super::{
    ModelProvider, ModelRequest, ModelResponse, ProviderError, StopReason, StreamEvent, Usage,
};
use crate::message::{ContentBlock, Message, Role};

/// The default model.
pub const DEFAULT_MODEL: &str = "claude-opus-5-5";
/// The default API base URL.
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";
/// The API version that this module speaks.
pub const API_VERSION: &str = "2026-10-21";
/// The beta flag for server-side refusal fallbacks.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Retries for 429, 5xx, and connection errors before the stream starts.
const MAX_RETRIES: u32 = 2;

/// Settings for [`AnthropicProvider`].
#[derive(Debug, Clone)]
pub struct AnthropicConfig {
    pub api_key: String,
    pub model: String,
    pub base_url: String,
    /// Ask the API to retry a refused request on a fallback model.
    pub fallbacks: bool,
}

impl AnthropicConfig {
    /// Read the settings from the environment.
    ///
    /// - `ANTHROPIC_API_KEY` (required)
    /// - `ANTHROPIC_BASE_URL` (optional)
    pub fn from_env(model: Option<String>) -> Result<Self, ProviderError> {
        let api_key = std::env::var("ANTHROPIC_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| {
                ProviderError::Config(
                    "ANTHROPIC_API_KEY is not set. Put it in .env or export it.".into(),
                )
            })?;
        Ok(Self {
            api_key,
            model: model.unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            base_url: std::env::var("ANTHROPIC_BASE_URL")
                .ok()
                .filter(|u| !u.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
            fallbacks: true,
        })
    }
}

/// A [`ModelProvider`] for the Anthropic Messages API.
pub struct AnthropicProvider {
    config: AnthropicConfig,
    http: reqwest::Client,
}

impl AnthropicProvider {
    pub fn new(config: AnthropicConfig) -> Result<Self, ProviderError> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(30))
            .read_timeout(Duration::from_secs(600))
            .build()?;
        Ok(Self { config, http })
    }

    pub fn model(&self) -> &str {
        &self.config.model
    }

    /// The JSON body for one request.
    pub fn request_body(&self, request: &ModelRequest) -> Value {
        let mut body = Map::new();
        body.insert("model".into(), json!(self.config.model));
        body.insert("max_tokens".into(), json!(request.max_tokens));
        body.insert("stream".into(), json!(true));
        if let Some(system) = &request.system {
            body.insert("system".into(), json!(system));
        }
        if !request.tools.is_empty() {
            let tools: Vec<Value> = request
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "input_schema": t.input_schema,
                    })
                })
                .collect();
            body.insert("tools".into(), Value::Array(tools));
        }
        body.insert(
            "messages".into(),
            Value::Array(request.messages.iter().map(message_to_json).collect()),
        );
        if self.config.fallbacks {
            body.insert("fallbacks".into(), json!("default"));
        }
        Value::Object(body)
    }

    async fn post(&self, body: &Value) -> Result<reqwest::Response, ProviderError> {
        let url = format!("{}/v1/messages", self.config.base_url.trim_end_matches('/'));
        let mut attempt = 0;
        loop {
            let mut req = self
                .http
                .post(&url)
                .header("x-api-key", &self.config.api_key)
                .header("anthropic-version", API_VERSION)
                .header("content-type", "application/json")
                .json(body);
            if self.config.fallbacks {
                req = req.header("anthropic-beta", FALLBACK_BETA);
            }
            let result = req.send().await;
            let retry_after = match &result {
                Ok(resp) if resp.status().is_success() => return Ok(result?),
                Ok(resp) if is_retryable(resp.status().as_u16()) && attempt < MAX_RETRIES => {
                    retry_delay(resp, attempt)
                }
                Ok(_) => {
                    let resp = result?;
                    let status = resp.status().as_u16();
                    let body = resp.text().await.unwrap_or_default();
                    return Err(ProviderError::Api { status, body });
                }
                Err(e) if (e.is_connect() || e.is_timeout()) && attempt < MAX_RETRIES => {
                    Duration::from_secs(1 << attempt)
                }
                Err(_) => return Err(result.unwrap_err().into()),
            };
            attempt += 1;
            tokio::time::sleep(retry_after).await;
        }
    }
}

fn is_retryable(status: u16) -> bool {
    matches!(status, 408 | 409 | 429) || status >= 500
}

fn retry_delay(resp: &reqwest::Response, attempt: u32) -> Duration {
    resp.headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .map(|s| Duration::from_secs(s.min(60)))
        .unwrap_or_else(|| Duration::from_secs(1 << attempt))
}

#[async_trait]
impl ModelProvider for AnthropicProvider {
    async fn send(
        &self,
        request: &ModelRequest,
        on_event: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<ModelResponse, ProviderError> {
        let body = self.request_body(request);
        let resp = self.post(&body).await?;
        let mut stream = resp.bytes_stream();
        let mut parser = SseParser::default();
        let mut state = StreamState::default();
        while let Some(chunk) = stream.next().await {
            for data in parser.push(&chunk?) {
                if state.handle(&data, on_event)? {
                    return state.finish();
                }
            }
        }
        // The stream ended without message_stop. Use what arrived if it is complete.
        state.finish()
    }
}

/// Turn one message into the API JSON shape.
pub fn message_to_json(message: &Message) -> Value {
    let role = match message.role {
        Role::User => "user",
        Role::Assistant => "assistant",
    };
    let content: Vec<Value> = message
        .content
        .iter()
        .map(|block| match block {
            ContentBlock::Text { text } => json!({ "type": "text", "text": text }),
            ContentBlock::ToolUse { id, name, input } => {
                json!({ "type": "tool_use", "id": id, "name": name, "input": input })
            }
            ContentBlock::ToolResult {
                tool_use_id,
                content,
                is_error,
            } => json!({
                "type": "tool_result",
                "tool_use_id": tool_use_id,
                "content": content,
                "is_error": is_error,
            }),
            ContentBlock::Opaque(value) => value.clone(),
        })
        .collect();
    json!({ "role": role, "content": content })
}

/// Splits a byte stream into SSE `data` payloads.
#[derive(Default)]
struct SseParser {
    buf: String,
}

impl SseParser {
    fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buf.push_str(&String::from_utf8_lossy(chunk));
        if self.buf.contains('\r') {
            self.buf = self.buf.replace("\r\n", "\n");
        }
        let mut out = Vec::new();
        while let Some(end) = self.buf.find("\n\n") {
            let event: String = self.buf.drain(..end + 2).collect();
            let data: Vec<&str> = event
                .lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .map(|d| d.strip_prefix(' ').unwrap_or(d))
                .collect();
            if !data.is_empty() {
                out.push(data.join("\n"));
            }
        }
        out
    }
}

/// Builds the response from stream events.
#[derive(Default)]
struct StreamState {
    blocks: Vec<Value>,
    partial_json: Vec<String>,
    stop_reason: Option<String>,
    usage: Usage,
}

impl StreamState {
    /// Handle one event. Returns `true` at `message_stop`.
    fn handle(
        &mut self,
        data: &str,
        on_event: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<bool, ProviderError> {
        let ev: Value = serde_json::from_str(data)
            .map_err(|e| ProviderError::Protocol(format!("bad event JSON: {e}")))?;
        match ev["type"].as_str().unwrap_or_default() {
            "message_start" => {
                let u = &ev["message"]["usage"];
                self.usage.input_tokens = u["input_tokens"].as_u64().unwrap_or(0)
                    + u["cache_read_input_tokens"].as_u64().unwrap_or(0)
                    + u["cache_creation_input_tokens"].as_u64().unwrap_or(0);
            }
            "content_block_start" => {
                let index = index_of(&ev)?;
                while self.blocks.len() <= index {
                    self.blocks.push(Value::Null);
                    self.partial_json.push(String::new());
                }
                self.blocks[index] = ev["content_block"].clone();
            }
            "content_block_delta" => {
                let index = index_of(&ev)?;
                let block = self
                    .blocks
                    .get_mut(index)
                    .ok_or_else(|| ProviderError::Protocol("delta for unknown block".into()))?;
                let delta = &ev["delta"];
                match delta["type"].as_str().unwrap_or_default() {
                    "text_delta" => {
                        let text = delta["text"].as_str().unwrap_or_default();
                        append_str(block, "text", text);
                        on_event(StreamEvent::TextDelta(text.to_string()));
                    }
                    "input_json_delta" => {
                        self.partial_json[index]
                            .push_str(delta["partial_json"].as_str().unwrap_or_default());
                    }
                    "thinking_delta" => {
                        append_str(
                            block,
                            "thinking",
                            delta["thinking"].as_str().unwrap_or_default(),
                        );
                    }
                    "signature_delta" => {
                        block["signature"] = delta["signature"].clone();
                    }
                    "citations_delta" => {
                        if let Some(list) = block["citations"].as_array_mut() {
                            list.push(delta["citation"].clone());
                        } else {
                            block["citations"] = json!([delta["citation"].clone()]);
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let index = index_of(&ev)?;
                if let Some(raw) = self.partial_json.get(index).filter(|s| !s.is_empty()) {
                    let input: Value = serde_json::from_str(raw).map_err(|e| {
                        ProviderError::Protocol(format!("bad tool input JSON: {e}"))
                    })?;
                    self.blocks[index]["input"] = input;
                }
            }
            "message_delta" => {
                if let Some(reason) = ev["delta"]["stop_reason"].as_str() {
                    self.stop_reason = Some(reason.to_string());
                }
                if let Some(out) = ev["usage"]["output_tokens"].as_u64() {
                    self.usage.output_tokens = out;
                }
            }
            "message_stop" => return Ok(true),
            "error" => {
                return Err(ProviderError::Api {
                    status: 0,
                    body: ev["error"].to_string(),
                });
            }
            _ => {} // ping and future event types
        }
        Ok(false)
    }

    fn finish(self) -> Result<ModelResponse, ProviderError> {
        let reason = self
            .stop_reason
            .ok_or_else(|| ProviderError::Protocol("the stream ended early".into()))?;
        let stop_reason = match reason.as_str() {
            "end_turn" | "stop_sequence" => StopReason::EndTurn,
            "tool_use" => StopReason::ToolUse,
            "max_tokens" => StopReason::MaxTokens,
            "refusal" => StopReason::Refusal,
            other => StopReason::Other(other.to_string()),
        };
        let content = self
            .blocks
            .into_iter()
            .filter(|b| !b.is_null())
            .map(block_from_json)
            .collect();
        Ok(ModelResponse {
            content,
            stop_reason,
            usage: self.usage,
        })
    }
}

fn index_of(ev: &Value) -> Result<usize, ProviderError> {
    ev["index"]
        .as_u64()
        .map(|i| i as usize)
        .ok_or_else(|| ProviderError::Protocol("event has no index".into()))
}

fn append_str(block: &mut Value, key: &str, more: &str) {
    let mut s = block[key].as_str().unwrap_or_default().to_string();
    s.push_str(more);
    block[key] = Value::String(s);
}

fn block_from_json(block: Value) -> ContentBlock {
    match block["type"].as_str() {
        Some("text") if block.get("citations").is_none() => ContentBlock::Text {
            text: block["text"].as_str().unwrap_or_default().to_string(),
        },
        Some("tool_use") => ContentBlock::ToolUse {
            id: block["id"].as_str().unwrap_or_default().to_string(),
            name: block["name"].as_str().unwrap_or_default().to_string(),
            input: if block["input"].is_null() {
                json!({})
            } else {
                block["input"].clone()
            },
        },
        _ => ContentBlock::Opaque(block),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(lines: &[Value]) -> String {
        lines
            .iter()
            .map(|v| format!("event: {}\ndata: {}\n\n", v["type"].as_str().unwrap(), v))
            .collect()
    }

    #[test]
    fn parses_a_streamed_tool_call() {
        let body = events(&[
            json!({"type":"message_start","message":{"usage":{"input_tokens":10}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Hi "}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"there"}}),
            json!({"type":"content_block_stop","index":1}),
            json!({"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"t1","name":"echo","input":{}}}),
            json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"text\":"}}),
            json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"\"x\"}"}}),
            json!({"type":"content_block_stop","index":2}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":7}}),
            json!({"type":"message_stop"}),
        ]);
        // Feed the bytes in small pieces to test the buffer.
        let mut parser = SseParser::default();
        let mut state = StreamState::default();
        let mut text = String::new();
        let mut done = false;
        for chunk in body.as_bytes().chunks(17) {
            for data in parser.push(chunk) {
                done |= state
                    .handle(&data, &mut |StreamEvent::TextDelta(t)| text.push_str(&t))
                    .unwrap();
            }
        }
        assert!(done);
        assert_eq!(text, "Hi there");
        let resp = state.finish().unwrap();
        assert_eq!(resp.stop_reason, StopReason::ToolUse);
        assert_eq!(
            resp.usage,
            Usage {
                input_tokens: 10,
                output_tokens: 7
            }
        );
        assert_eq!(
            resp.content[0],
            ContentBlock::Opaque(json!({"type":"thinking","thinking":"","signature":"sig"}))
        );
        assert_eq!(
            resp.content[1],
            ContentBlock::Text {
                text: "Hi there".into()
            }
        );
        assert_eq!(
            resp.content[2],
            ContentBlock::ToolUse {
                id: "t1".into(),
                name: "echo".into(),
                input: json!({"text":"x"})
            }
        );
    }

    #[test]
    fn request_body_has_tools_and_round_trips_blocks() {
        let provider = AnthropicProvider::new(AnthropicConfig {
            api_key: "k".into(),
            model: "m".into(),
            base_url: DEFAULT_BASE_URL.into(),
            fallbacks: false,
        })
        .unwrap();
        let req = ModelRequest {
            system: Some("sys".into()),
            messages: vec![Message {
                role: Role::Assistant,
                content: vec![ContentBlock::Opaque(
                    json!({"type":"thinking","thinking":"","signature":"s"}),
                )],
            }],
            tools: vec![crate::ToolDef {
                name: "echo".into(),
                description: "d".into(),
                input_schema: json!({"type":"object"}),
            }],
            max_tokens: 100,
        };
        let body = provider.request_body(&req);
        assert_eq!(body["model"], "m");
        assert_eq!(body["system"], "sys");
        assert_eq!(body["stream"], true);
        assert_eq!(body["tools"][0]["name"], "echo");
        assert_eq!(body["messages"][0]["content"][0]["signature"], "s");
        assert!(body.get("fallbacks").is_none());
        assert!(body.get("temperature").is_none());
    }
}
