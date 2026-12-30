//! Round 11 provider integration depth: real loopback HTTP server, raw
//! chunked framing, partial streams, malformed SSE, empty completion and
//! provider-specific error shapes. Complements e2e_mock_provider (normal
//! streaming, 429/503 retry, sampling).
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use boc_core::provider::{ChatRequest, OpenAiClient, StreamEvent};
use boc_core::Message;

/// Start a one-shot raw HTTP server. The closure receives the accepted
/// stream after the request head/body has been drained.
fn raw_server<F>(write_response: F) -> String
where
    F: FnOnce(&mut std::net::TcpStream) + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let header_end = loop {
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            };
            let head = String::from_utf8_lossy(&buf[..header_end]).to_lowercase();
            let cl: usize = head
                .lines()
                .find_map(|l| {
                    l.strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse().ok())
                })
                .unwrap_or(0);
            while buf.len() < header_end + cl {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            write_response(&mut stream);
            let _ = stream.flush();
        }
    });
    format!("http://{addr}/v1")
}

fn chunk(data: &[u8]) -> Vec<u8> {
    let mut out = format!("{:x}\r\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\r\n");
    out
}

fn sse_chunk(content: &str, finish: Option<&str>) -> String {
    let v =
        serde_json::json!({"choices": [{"delta": {"content": content}, "finish_reason": finish}]});
    format!("data: {v}\n\n")
}

#[tokio::test]
async fn chunked_transfer_encoding_stream_is_parsed() {
    let payload = format!(
        "{}data: [DONE]\n\n",
        sse_chunk("chunked works", Some("stop"))
    );
    let base = raw_server(move |s| {
        let mut head = b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n".to_vec();
        for part in payload.as_bytes().chunks(13) {
            head.extend_from_slice(&chunk(part));
        }
        head.extend_from_slice(b"0\r\n\r\n");
        // write in two syscalls to exercise partial socket reads
        let mid = head.len() / 2;
        let _ = s.write_all(&head[..mid]);
        std::thread::sleep(Duration::from_millis(10));
        let _ = s.write_all(&head[mid..]);
    });
    let client = OpenAiClient::new(base, Some("test-key".into()));
    let req = ChatRequest::new("m", vec![Message::user("hi")]);
    let mut terminals = 0;
    let msg = client
        .chat_stream(&req, &mut |e: StreamEvent| {
            if e.is_terminal() {
                terminals += 1;
            }
        })
        .await
        .expect("chunked SSE must parse");
    assert_eq!(msg.content, "chunked works");
    assert_eq!(terminals, 1);
}

#[tokio::test]
async fn mid_stream_disconnect_is_error_not_silent_partial_success() {
    let base = raw_server(|s| {
        let mut out = b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n".to_vec();
        let first = sse_chunk("partial before disconnect", None);
        out.extend_from_slice(&chunk(first.as_bytes()));
        let _ = s.write_all(&out);
        // Close WITHOUT the terminating 0-length chunk: a truncation mid-body.
    });
    let client = OpenAiClient::new(base, Some("test-key".into()));
    let req = ChatRequest::new("m", vec![Message::user("hi")]);
    let mut terminals = 0;
    let mut saw_error = false;
    let res = client
        .chat_stream(&req, &mut |e: StreamEvent| {
            if e.is_terminal() {
                terminals += 1;
            }
            if matches!(e, StreamEvent::Error(_)) {
                saw_error = true;
            }
        })
        .await;
    assert!(
        res.is_err(),
        "truncated chunked stream must not look like success"
    );
    assert_eq!(terminals, 1, "exactly one terminal event");
    assert!(saw_error, "terminal event must be Error");
}

#[tokio::test]
async fn malformed_json_mid_stream_terminates_with_one_error() {
    let base = raw_server(|s| {
        let body = format!(
            "{}data: {{not-json}}\n\ndata: [DONE]\n\n",
            sse_chunk("before malformed", None)
        );
        let head = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        );
        let _ = s.write_all(head.as_bytes());
        let _ = s.write_all(body.as_bytes());
    });
    let client = OpenAiClient::new(base, Some("test-key".into()));
    let req = ChatRequest::new("m", vec![Message::user("hi")]);
    let mut terminals = 0;
    let res = client
        .chat_stream(&req, &mut |e: StreamEvent| {
            if e.is_terminal() {
                terminals += 1;
            }
        })
        .await;
    assert!(res.is_err(), "malformed SSE JSON must be an error");
    assert_eq!(terminals, 1, "exactly one terminal Error event");
}

#[tokio::test]
async fn empty_done_stream_is_bounded_empty_message() {
    let base = raw_server(|s| {
        let body = "data: [DONE]\n\n";
        let head = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        );
        let _ = s.write_all(head.as_bytes());
        let _ = s.write_all(body.as_bytes());
    });
    let client = OpenAiClient::new(base, Some("test-key".into()));
    let req = ChatRequest::new("m", vec![Message::user("hi")]);
    let mut terminals = 0;
    let msg = client
        .chat_stream(&req, &mut |e: StreamEvent| {
            if e.is_terminal() {
                terminals += 1;
            }
        })
        .await
        .expect("empty [DONE] stream is a valid empty completion");
    assert_eq!(msg.content, "");
    assert!(msg.tool_calls.is_empty());
    assert_eq!(terminals, 1);
}

#[tokio::test]
async fn provider_error_shapes_never_panic() {
    for (status, body, must_contain) in [
        (
            400u16,
            r#"{"error":{"message":"bad model","type":"invalid_request_error"}}"#,
            "bad model",
        ),
        (401, r#"{"error":"invalid api key"}"#, "invalid api key"),
        (403, r#"{"detail":"forbidden here"}"#, "forbidden here"),
        (418, r#"not json at all"#, "418"),
    ] {
        let body = body.to_string();
        let base = raw_server(move |s| {
            let head = format!(
                "HTTP/1.1 {status} Error\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(body.as_bytes());
        });
        let client = OpenAiClient::new(base, Some("test-key".into()));
        let req = ChatRequest::new("m", vec![Message::user("hi")]);
        let err = client.chat(&req).await.expect_err("HTTP error must fail");
        let text = err.to_string();
        assert!(text.contains(must_contain), "status {status}: {text}");
    }
}
