//! End-to-end integration test: a real HTTP mock provider on
//! localhost, driven through the real `OpenAiClient` /
//! `OpenAiProvider` / `AgentLoop` stack — no in-process mock
//! `ChatProvider`, no scripted SSE parser replay. This is the only
//! test that exercises the actual wire: request serialization,
//! bearer auth, SSE over a socket, tool execution against a real
//! project directory, and the tool result going back out in the
//! next request body.
//!
//! The mock is a hand-rolled HTTP/1.1 server on a std thread
//! (no new dev-dependencies): it serves a queue of scripted
//! responses, one per connection, and records every request.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use boc_core::agent::{AgentEvent, AgentLoop, OpenAiProvider, SyncApprovalGate};
use boc_core::provider::{ChatRequest, OpenAiClient};
use boc_core::tools::{approve_all, ToolRegistry};
use boc_core::{Message, Role};
use serde_json::{json, Value};

struct Scripted {
    status: u16,
    content_type: &'static str,
    body: String,
    extra_headers: Vec<(&'static str, String)>,
}

fn sse(body: String) -> Scripted {
    Scripted {
        status: 200,
        content_type: "text/event-stream",
        body,
        extra_headers: Vec::new(),
    }
}

fn error_with_retry_after(status: u16, retry_after: &str) -> Scripted {
    Scripted {
        status,
        content_type: "application/json",
        body: json!({"error": {"message": "slow down"}}).to_string(),
        extra_headers: vec![("retry-after", retry_after.to_string())],
    }
}

fn json_resp(status: u16, body: Value) -> Scripted {
    Scripted {
        status,
        content_type: "application/json",
        body: body.to_string(),
        extra_headers: Vec::new(),
    }
}

#[derive(Debug)]
struct Recorded {
    method: String,
    path: String,
    authorization: Option<String>,
    body: Value,
}

struct MockServer {
    base_url: String,
    recorded: Arc<Mutex<Vec<Recorded>>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl MockServer {
    fn start(script: Vec<Scripted>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let recorded_thread = Arc::clone(&recorded);
        let handle = std::thread::spawn(move || {
            let mut queue: VecDeque<Scripted> = script.into();
            while let Some(resp) = queue.pop_front() {
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(_) => return,
                };
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                    .ok();
                // Read headers, then exactly content-length bytes.
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let header_end = loop {
                    if let Some(pos) = find(&buf, b"\r\n\r\n") {
                        break pos + 4;
                    }
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let content_length: usize = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse().ok())
                    })
                    .unwrap_or(0);
                while buf.len() < header_end + content_length {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let mut parts = head.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let path = parts.next().unwrap_or("").to_string();
                let authorization = head.lines().find_map(|l| {
                    let (name, value) = l.split_once(':')?;
                    name.eq_ignore_ascii_case("authorization")
                        .then(|| value.trim().to_string())
                });
                let body: Value =
                    serde_json::from_slice(&buf[header_end..header_end + content_length])
                        .unwrap_or(Value::Null);
                recorded_thread.lock().unwrap().push(Recorded {
                    method,
                    path,
                    authorization,
                    body,
                });
                let reason = if resp.status == 200 { "OK" } else { "Error" };
                let extra: String = resp
                    .extra_headers
                    .iter()
                    .map(|(name, value)| format!("{name}: {value}\r\n"))
                    .collect();
                let out = format!(
                    "HTTP/1.1 {} {}\r\ncontent-type: {}\r\ncontent-length: {}\r\n{extra}connection: close\r\n\r\n{}",
                    resp.status,
                    reason,
                    resp.content_type,
                    resp.body.len(),
                    resp.body
                );
                let _ = stream.write_all(out.as_bytes());
                let _ = stream.flush();
            }
        });
        Self {
            base_url: format!("http://{addr}/v1"),
            recorded,
            handle: Some(handle),
        }
    }

    fn requests(&self) -> Vec<Recorded> {
        // The server thread finishes after the last scripted
        // response; join it so `recorded` is complete. Taking the
        // handle makes this callable once — tests call it once.
        // (Recorded is not Clone; drain instead.)
        self.recorded.lock().unwrap().drain(..).collect()
    }

    fn finish(mut self) -> Vec<Recorded> {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        self.requests()
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn sse_chunk(delta: Value, finish_reason: Option<&str>) -> String {
    let chunk = json!({
        "id": "chatcmpl-mock",
        "object": "chat.completion.chunk",
        "model": "mock-model",
        "choices": [{
            "index": 0,
            "delta": delta,
            "finish_reason": finish_reason,
        }],
    });
    format!("data: {chunk}\n\n")
}

#[tokio::test]
async fn e2e_streaming_tool_call_round_trip_over_real_http() {
    // Step 1: the model streams a read_file tool call, arguments
    // split across deltas. Step 2: it answers from the tool result.
    let step1 = [
        sse_chunk(json!({"role": "assistant", "content": ""}), None),
        sse_chunk(
            json!({"tool_calls": [{
                "index": 0, "id": "call_e2e", "type": "function",
                "function": {"name": "read_file", "arguments": "{\"path\": \"no"},
            }]}),
            None,
        ),
        sse_chunk(
            json!({"tool_calls": [{
                "index": 0,
                "function": {"arguments": "te.txt\"}"},
            }]}),
            None,
        ),
        sse_chunk(json!({}), Some("tool_calls")),
        "data: [DONE]\n\n".to_string(),
    ]
    .concat();
    let step2 = [
        sse_chunk(json!({"role": "assistant", "content": "The secret "}), None),
        sse_chunk(json!({"content": "is 42."}), None),
        sse_chunk(json!({}), Some("stop")),
        format!(
            "data: {}\n\n",
            json!({
                "id": "chatcmpl-mock", "object": "chat.completion.chunk",
                "model": "mock-model", "choices": [],
                "usage": {"prompt_tokens": 11, "completion_tokens": 5, "total_tokens": 16},
            })
        ),
        "data: [DONE]\n\n".to_string(),
    ]
    .concat();
    let server = MockServer::start(vec![sse(step1), sse(step2)]);

    let root = std::env::temp_dir().join(format!("boc-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("note.txt"), "the secret is 42").unwrap();

    let client = OpenAiClient::new(server.base_url.clone(), Some("test-key".into()));
    let provider = OpenAiProvider::new(client, "mock-model").with_include_usage(true);
    let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
        .with_system_prompt("You are helpful.")
        .with_max_steps(5);
    let gate = SyncApprovalGate(&approve_all);
    let mut events = Vec::new();
    let transcript = agent
        .run_streaming("what is in note.txt?", &gate, &mut |e| events.push(e))
        .await
        .unwrap();

    // Transcript: system, user, assistant(tool call), tool, assistant.
    assert_eq!(transcript.len(), 5, "{transcript:?}");
    assert_eq!(transcript[2].tool_calls.len(), 1);
    assert_eq!(transcript[2].tool_calls[0].name, "read_file");
    assert_eq!(transcript[3].role, Role::Tool);
    assert_eq!(transcript[3].tool_call_id.as_deref(), Some("call_e2e"));
    assert!(transcript[3].content.contains("the secret is 42"));
    assert_eq!(transcript[4].content, "The secret is 42.");

    // Events: assembled tool call + ok result, text deltas that
    // concatenate to the final answer, exactly one terminal Done.
    assert!(events
        .iter()
        .any(|e| matches!(e, AgentEvent::ToolCall(c) if c.name == "read_file")));
    assert!(events.iter().any(|e| matches!(
        e,
        AgentEvent::ToolResult { is_error: false, output, .. } if output.contains("42")
    )));
    let streamed: String = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::TextDelta(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(streamed, "The secret is 42.");
    assert_eq!(events.iter().filter(|e| e.is_terminal()).count(), 1);
    assert!(matches!(events.last(), Some(AgentEvent::Done(_))));

    // Wire: two POSTs, bearer auth, streaming + tools + model on
    // the first; the tool result (with its call id) on the second.
    let requests = server.finish();
    assert_eq!(requests.len(), 2, "{requests:?}");
    for req in &requests {
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/v1/chat/completions");
        assert_eq!(req.authorization.as_deref(), Some("Bearer test-key"));
        assert_eq!(req.body["model"], "mock-model");
        assert_eq!(req.body["stream"], true);
    }
    let tool_names: Vec<&str> = requests[0].body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    assert!(tool_names.contains(&"read_file"), "{tool_names:?}");
    let second_messages = requests[1].body["messages"].as_array().unwrap();
    let tool_msg = second_messages
        .iter()
        .find(|m| m["role"] == "tool")
        .expect("second request must carry the tool result");
    assert_eq!(tool_msg["tool_call_id"], "call_e2e");
    assert!(tool_msg["content"].as_str().unwrap().contains("42"));
    // The assistant tool call itself round-tripped too.
    assert!(second_messages
        .iter()
        .any(|m| { m["tool_calls"][0]["function"]["name"] == "read_file" }));

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn e2e_models_non_streaming_chat_and_http_error() {
    let server = MockServer::start(vec![
        json_resp(
            200,
            json!({"object": "list", "data": [
                {"id": "mock-model", "object": "model"},
                {"id": "mock-free", "object": "model"},
            ]}),
        ),
        json_resp(
            200,
            json!({
                "id": "chatcmpl-mock", "object": "chat.completion",
                "model": "mock-model",
                "choices": [{
                    "index": 0,
                    "message": {"role": "assistant", "content": "pong"},
                    "finish_reason": "stop",
                }],
            }),
        ),
        json_resp(401, json!({"error": {"message": "bad key"}})),
    ]);
    let client = OpenAiClient::new(server.base_url.clone(), Some("test-key".into()));

    let models = client.list_models().await.unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "mock-model");

    let reply = client
        .chat(&ChatRequest::new("mock-model", vec![Message::user("ping")]))
        .await
        .unwrap();
    assert_eq!(reply.content, "pong");

    // A provider HTTP error surfaces as an error naming the status,
    // not as an empty/hung turn.
    let err = client
        .chat(&ChatRequest::new("mock-model", vec![Message::user("ping")]))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("401"), "{err}");

    let requests = server.finish();
    assert_eq!(requests.len(), 3, "{requests:?}");
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, "/v1/models");
    assert_eq!(requests[1].body["stream"], false);
}

/// Round 62: transient provider failures retry before any
/// content streams — over real HTTP, through the real client.
#[tokio::test]
async fn e2e_transient_failures_retry_before_streaming() {
    use boc_core::provider::{RetryPolicy, StreamEvent};
    use std::time::Duration;
    let tiny = RetryPolicy::with_delays(3, Duration::from_millis(1), Duration::from_secs(60));
    let ok_sse = [
        sse_chunk(json!({"role": "assistant", "content": "recovered"}), None),
        sse_chunk(json!({}), Some("stop")),
        "data: [DONE]\n\n".to_string(),
    ]
    .concat();
    let request = || ChatRequest::new("mock-model", vec![Message::user("hi")]).stream(true);

    // 429 (Retry-After: 0) then 503 then success: two announced
    // retries, three requests, one terminal Done, no Error.
    let server = MockServer::start(vec![
        error_with_retry_after(429, "0"),
        json_resp(503, json!({"error": {"message": "overloaded"}})),
        sse(ok_sse.clone()),
    ]);
    let client =
        OpenAiClient::new(server.base_url.clone(), Some("test-key".into())).with_retry_policy(tiny);
    let mut events = Vec::new();
    let message = client
        .chat_stream(&request(), |e| events.push(e))
        .await
        .unwrap();
    assert_eq!(message.content, "recovered");
    let retries: Vec<&StreamEvent> = events
        .iter()
        .filter(|e| matches!(e, StreamEvent::Retrying { .. }))
        .collect();
    assert_eq!(retries.len(), 2, "{events:?}");
    assert!(matches!(
        retries[0],
        StreamEvent::Retrying { attempt: 1, max_retries: 3, delay_ms: 0, reason }
            if reason.contains("429")
    ));
    assert!(matches!(
        retries[1],
        StreamEvent::Retrying { attempt: 2, reason, .. } if reason.contains("503")
    ));
    assert_eq!(events.iter().filter(|e| e.is_terminal()).count(), 1);
    assert!(matches!(events.last(), Some(StreamEvent::Done)));
    assert_eq!(server.finish().len(), 3);

    // Default policy (no opt-in): the same 429 fails at once.
    let server = MockServer::start(vec![error_with_retry_after(429, "0")]);
    let client = OpenAiClient::new(server.base_url.clone(), Some("test-key".into()));
    let mut events = Vec::new();
    let err = client
        .chat_stream(&request(), |e| events.push(e))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("429"), "{err}");
    assert!(!err.to_string().contains("retry"), "{err}");
    assert_eq!(events.len(), 1, "only the terminal error: {events:?}");
    assert_eq!(server.finish().len(), 1);

    // 401 is never retried even with a policy: the scripted
    // success behind it is never requested.
    let server = MockServer::start(vec![
        json_resp(401, json!({"error": {"message": "bad key"}})),
        sse(ok_sse.clone()),
    ]);
    let client =
        OpenAiClient::new(server.base_url.clone(), Some("test-key".into())).with_retry_policy(tiny);
    let err = client.chat_stream(&request(), |_| {}).await.unwrap_err();
    assert!(err.to_string().contains("401"), "{err}");
    assert_eq!(server.requests().len(), 1);
    // (Server thread stays blocked on the unrequested scripted
    // response; the test process reaps it.)

    // Budget spent: the final error says the retries happened.
    let server = MockServer::start(vec![
        error_with_retry_after(429, "0"),
        error_with_retry_after(429, "0"),
    ]);
    let client =
        OpenAiClient::new(server.base_url.clone(), Some("test-key".into())).with_retry_policy(
            RetryPolicy::with_delays(1, Duration::from_millis(1), Duration::from_secs(60)),
        );
    let mut events = Vec::new();
    let err = client
        .chat_stream(&request(), |e| events.push(e))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("(after 1 retry)"), "{err}");
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, StreamEvent::Retrying { .. }))
            .count(),
        1
    );
    assert_eq!(server.finish().len(), 2);

    // Retry-After beyond the policy cap: not retried early.
    let server = MockServer::start(vec![error_with_retry_after(429, "3600")]);
    let client =
        OpenAiClient::new(server.base_url.clone(), Some("test-key".into())).with_retry_policy(tiny);
    let err = client.chat_stream(&request(), |_| {}).await.unwrap_err();
    assert!(err.to_string().contains("429"), "{err}");
    assert_eq!(server.finish().len(), 1);

    // Non-streaming form retries too (compaction summaries).
    let server = MockServer::start(vec![
        json_resp(500, json!({"error": {"message": "boom"}})),
        json_resp(
            200,
            json!({"choices": [{"message": {"role": "assistant", "content": "summary"}}]}),
        ),
    ]);
    let client =
        OpenAiClient::new(server.base_url.clone(), Some("test-key".into())).with_retry_policy(tiny);
    let message = client
        .chat(&ChatRequest::new("mock-model", vec![Message::user("hi")]))
        .await
        .unwrap();
    assert_eq!(message.content, "summary");
    assert_eq!(server.finish().len(), 2);
}

/// Round 63: sampling controls reach the wire only when set —
/// over real HTTP, through the real provider adapter. Unset
/// means the fields are absent (provider defaults apply, and
/// models that reject either field keep working); set means
/// `temperature` / `max_tokens` ride every call, streaming and
/// non-streaming alike. Round 65 adds `seed` to the same rule:
/// absent unasked, present (0 included) when set. Round 66
/// adds `reasoning_effort` to the same rule, round 75 `top_p`,
/// round 76 `frequency_penalty` / `presence_penalty`, round 77
/// `parallel_tool_calls` — with one difference: it rides only
/// calls that offer tools, so the non-streaming no-tools call
/// (compaction shape) must not carry it. Round 78 adds
/// `stop_sequences` (sent as the `stop` array) to the
/// every-call rule: absent unasked, present on the agent call
/// and the no-tools compaction shape alike. Round 79 adds
/// `response_format` with the opposite compaction rule:
/// present on the agent call and on a plain no-tools call,
/// absent on the `chat_plain` compaction-summary shape —
/// a summary stays prose even when the reply was asked
/// for as JSON. Round 80 adds `tool_choice`: unset keeps
/// the pre-round-80 `"auto"` on the tools-offered agent
/// call, `required` replaces it there, and no-tools calls
/// (plain and compaction shape alike) send no field.
/// Round 81 adds `top_k`: absent unasked, present on
/// every set call (agent, plain and compaction alike).
/// Round 82 adds `min_p` to the same every-call rule.
#[tokio::test]
async fn e2e_sampling_controls_sent_only_when_set() {
    let stream_reply = [
        sse_chunk(json!({"role": "assistant", "content": "ok"}), None),
        sse_chunk(json!({}), Some("stop")),
        "data: [DONE]\n\n".to_string(),
    ]
    .concat();
    let json_reply = || {
        json_resp(
            200,
            json!({
                "id": "chatcmpl-mock", "object": "chat.completion",
                "model": "mock-model",
                "choices": [{
                    "index": 0,
                    "message": {"role": "assistant", "content": "ok"},
                    "finish_reason": "stop",
                }],
            }),
        )
    };
    let server = MockServer::start(vec![
        sse(stream_reply.clone()),
        sse(stream_reply),
        json_reply(),
        json_reply(),
    ]);
    let root = std::env::temp_dir().join(format!("boc-e2e-sampling-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();

    // Default provider: neither field on the wire.
    let client = OpenAiClient::new(server.base_url.clone(), Some("test-key".into()));
    let provider = OpenAiProvider::new(client, "mock-model");
    assert_eq!(provider.temperature(), None);
    assert_eq!(provider.top_p(), None);
    assert_eq!(provider.top_k(), None);
    assert_eq!(provider.min_p(), None);
    assert_eq!(provider.frequency_penalty(), None);
    assert_eq!(provider.presence_penalty(), None);
    assert_eq!(provider.max_tokens(), None);
    assert_eq!(provider.seed(), None);
    assert_eq!(provider.reasoning_effort(), None);
    assert_eq!(provider.parallel_tool_calls(), None);
    assert!(provider.stop_sequences().is_empty());
    assert_eq!(provider.response_format(), None);
    assert_eq!(provider.tool_choice(), None);
    let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_max_steps(2);
    let gate = SyncApprovalGate(&approve_all);
    agent.run_streaming("hi", &gate, &mut |_| {}).await.unwrap();

    // Sampling set: both fields on the streaming call, and on
    // the non-streaming form (compaction summaries) too.
    let client = OpenAiClient::new(server.base_url.clone(), Some("test-key".into()));
    let provider =
        OpenAiProvider::new(client, "mock-model").with_sampling(boc_core::SamplingParams {
            temperature: Some(0.2),
            top_p: Some(0.9),
            top_k: Some(40),
            min_p: Some(0.1),
            frequency_penalty: Some(0.5),
            presence_penalty: Some(-0.5),
            max_output_tokens: Some(4096),
            seed: Some(42),
            reasoning_effort: Some(boc_core::ReasoningEffort::High),
            parallel_tool_calls: Some(false),
            stop_sequences: Some(vec!["END".to_string(), "\n\n".to_string()]),
            response_format: Some(boc_core::ResponseFormat::Json),
            tool_choice: Some(boc_core::ToolChoice::Required),
            verbosity: Some(boc_core::Verbosity::Low),
        });
    assert_eq!(provider.temperature(), Some(0.2));
    assert_eq!(provider.top_p(), Some(0.9));
    assert_eq!(provider.top_k(), Some(40));
    assert_eq!(provider.min_p(), Some(0.1));
    assert_eq!(provider.frequency_penalty(), Some(0.5));
    assert_eq!(provider.presence_penalty(), Some(-0.5));
    assert_eq!(provider.max_tokens(), Some(4096));
    assert_eq!(provider.seed(), Some(42));
    assert_eq!(
        provider.reasoning_effort(),
        Some(boc_core::ReasoningEffort::High)
    );
    assert_eq!(provider.parallel_tool_calls(), Some(false));
    assert_eq!(
        provider.stop_sequences(),
        ["END".to_string(), "\n\n".to_string()].as_slice()
    );
    assert_eq!(
        provider.response_format(),
        Some(boc_core::ResponseFormat::Json)
    );
    assert_eq!(provider.tool_choice(), Some(boc_core::ToolChoice::Required));
    assert_eq!(provider.verbosity(), Some(boc_core::Verbosity::Low));
    let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_max_steps(2);
    agent
        .run_streaming("hi again", &gate, &mut |_| {})
        .await
        .unwrap();
    let client = OpenAiClient::new(server.base_url.clone(), Some("test-key".into()));
    let provider =
        OpenAiProvider::new(client, "mock-model").with_sampling(boc_core::SamplingParams {
            temperature: Some(0.2),
            top_p: Some(0.9),
            top_k: Some(40),
            min_p: Some(0.1),
            frequency_penalty: Some(0.5),
            presence_penalty: Some(-0.5),
            max_output_tokens: Some(4096),
            seed: Some(42),
            reasoning_effort: Some(boc_core::ReasoningEffort::High),
            parallel_tool_calls: Some(false),
            stop_sequences: Some(vec!["END".to_string(), "\n\n".to_string()]),
            response_format: Some(boc_core::ResponseFormat::Json),
            tool_choice: Some(boc_core::ToolChoice::Required),
            verbosity: Some(boc_core::Verbosity::Low),
        });
    use boc_core::agent::ChatProvider as _;
    let reply = provider
        .chat(&[Message::user("summarize")], &[])
        .await
        .unwrap();
    assert_eq!(reply.content, "ok");
    // The compaction-summary shape (round 79): same
    // provider, prose call — no response_format, though
    // every other control still rides.
    let reply = provider
        .chat_plain(&[Message::user("summarize this history")])
        .await
        .unwrap();
    assert_eq!(reply.content, "ok");

    let requests = server.finish();
    assert_eq!(requests.len(), 4, "{requests:?}");
    assert!(
        requests[0].body.get("temperature").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("top_p").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("top_k").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("min_p").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("frequency_penalty").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("presence_penalty").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("max_tokens").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("seed").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("reasoning_effort").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("parallel_tool_calls").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("stop").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("verbosity").is_none(),
        "{}",
        requests[0].body
    );
    assert!(
        requests[0].body.get("response_format").is_none(),
        "{}",
        requests[0].body
    );
    // Tool choice (round 80): unset is the pre-round-80
    // "auto" beside the offered tools, not an absent field.
    assert_eq!(
        requests[0].body["tool_choice"], "auto",
        "{}",
        requests[0].body
    );
    // Tools offered (agent call): the ask rides. No tools
    // (compaction shape): it does not, though every sampling
    // field below still does.
    assert_eq!(
        requests[1].body["parallel_tool_calls"],
        json!(false),
        "{}",
        requests[1].body
    );
    assert!(
        requests[2].body.get("parallel_tool_calls").is_none(),
        "{}",
        requests[2].body
    );
    // Response format (round 79): on the agent call and
    // the plain no-tools call, off the chat_plain
    // compaction shape.
    for req in &requests[1..3] {
        assert_eq!(
            req.body["response_format"],
            json!({ "type": "json_object" }),
            "{}",
            req.body
        );
    }
    assert!(
        requests[3].body.get("response_format").is_none(),
        "{}",
        requests[3].body
    );
    // Tool choice set: "required" on the tools-offered
    // agent call, absent on both no-tools shapes.
    assert_eq!(
        requests[1].body["tool_choice"], "required",
        "{}",
        requests[1].body
    );
    for req in &requests[2..] {
        assert!(req.body.get("tool_choice").is_none(), "{}", req.body);
    }
    for req in &requests[1..] {
        assert_eq!(req.body["temperature"], json!(0.2), "{}", req.body);
        assert_eq!(req.body["top_p"], json!(0.9), "{}", req.body);
        assert_eq!(req.body["top_k"], 40, "{}", req.body);
        assert_eq!(req.body["min_p"], json!(0.1), "{}", req.body);
        assert_eq!(req.body["frequency_penalty"], json!(0.5), "{}", req.body);
        assert_eq!(req.body["presence_penalty"], json!(-0.5), "{}", req.body);
        assert_eq!(req.body["max_tokens"], 4096, "{}", req.body);
        assert_eq!(req.body["seed"], 42, "{}", req.body);
        assert_eq!(req.body["reasoning_effort"], "high", "{}", req.body);
        assert_eq!(req.body["verbosity"], "low", "{}", req.body);
        assert_eq!(req.body["stop"], json!(["END", "\n\n"]), "{}", req.body);
    }
    std::fs::remove_dir_all(&root).ok();
}

/// Round 83: Experiential Labs wire guard over real HTTP.
/// The preset is pointed at the local mock (fixture key
/// only — no real key, no external endpoint contacted).
/// Even when sampling asks for `parallel_tool_calls` and
/// a `medium` reasoning effort, neither field reaches
/// the wire; `max` (an allowed variant) does, and
/// `parallel_tool_calls` still does not. The CLI/shell
/// refuse medium earlier with an explanation — this is
/// the provider-level safety net behind that guard.
#[tokio::test]
async fn e2e_experiential_labs_never_sends_parallel_or_medium() {
    let stream_reply = [
        sse_chunk(json!({"role": "assistant", "content": "ok"}), None),
        sse_chunk(json!({}), Some("stop")),
        "data: [DONE]\n\n".to_string(),
    ]
    .concat();
    let server = MockServer::start(vec![sse(stream_reply.clone()), sse(stream_reply)]);
    let root = std::env::temp_dir().join(format!("boc-e2e-experiential-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let gate = SyncApprovalGate(&approve_all);

    let mut preset = boc_core::provider::preset_by_id(boc_core::EXPERIENTIAL_LABS_PRESET_ID)
        .expect("experiential-labs preset exists");
    preset.base_url = server.base_url.clone();

    // Forbidden combination asked for explicitly: both
    // fields stripped before the wire, getters agree.
    let provider = OpenAiProvider::from_preset(
        &preset,
        Some("fixture-key-never-real"),
        boc_core::EXPERIENTIAL_LABS_MODEL_ID,
    )
    .with_sampling(boc_core::SamplingParams {
        reasoning_effort: Some(boc_core::ReasoningEffort::Medium),
        parallel_tool_calls: Some(false),
        ..boc_core::SamplingParams::default()
    });
    assert_eq!(provider.reasoning_effort(), None);
    assert_eq!(provider.parallel_tool_calls(), None);
    let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_max_steps(2);
    agent.run_streaming("hi", &gate, &mut |_| {}).await.unwrap();

    // Allowed variant: max rides, parallel still stripped
    // even when explicitly allowed by the caller.
    let provider = OpenAiProvider::from_preset(
        &preset,
        Some("fixture-key-never-real"),
        boc_core::EXPERIENTIAL_LABS_MODEL_ID,
    )
    .with_sampling(boc_core::SamplingParams {
        reasoning_effort: Some(boc_core::ReasoningEffort::Max),
        parallel_tool_calls: Some(true),
        ..boc_core::SamplingParams::default()
    });
    assert_eq!(
        provider.reasoning_effort(),
        Some(boc_core::ReasoningEffort::Max)
    );
    assert_eq!(provider.parallel_tool_calls(), None);
    let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_max_steps(2);
    agent
        .run_streaming("hi again", &gate, &mut |_| {})
        .await
        .unwrap();

    let requests = server.finish();
    assert_eq!(requests.len(), 2, "{requests:?}");
    for req in &requests {
        assert_eq!(req.body["model"], boc_core::EXPERIENTIAL_LABS_MODEL_ID);
        assert!(
            req.body.get("parallel_tool_calls").is_none(),
            "{}",
            req.body
        );
        assert!(
            req.body.get("tools").is_some(),
            "tools offered: {}",
            req.body
        );
        assert_eq!(
            req.authorization.as_deref(),
            Some("Bearer fixture-key-never-real")
        );
    }
    assert!(
        requests[0].body.get("reasoning_effort").is_none(),
        "{}",
        requests[0].body
    );
    assert_eq!(requests[1].body["reasoning_effort"], "max");
    std::fs::remove_dir_all(&root).ok();
}
