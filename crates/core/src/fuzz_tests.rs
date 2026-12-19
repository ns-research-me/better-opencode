//! Deterministic fuzz/property tests for the parsers that consume
//! untrusted bytes: provider SSE, LSP framing, MCP messages, OAuth
//! callbacks, web URL/HTML handling. No fuzzing dependency (the
//! workspace builds offline); a seeded xorshift RNG makes every
//! failure reproducible — the seed is in the panic message context
//! via the iteration count. Invariants, not exact outputs: never
//! panic, at most one terminal event, chunking must not change the
//! result, caps must trip instead of growing without bound.

use serde_json::{json, Value};

use crate::lsp::LspFramer;
use crate::mcp::client::{format_tool_result, namespaced_tool_name, McpToolInfo};
use crate::provider::{parse_sse_events, SseStreamParser, StreamEvent, MAX_SSE_LINE_BYTES};

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn bytes(&mut self, max: usize) -> Vec<u8> {
        let len = self.below(max);
        (0..len).map(|_| self.next() as u8).collect()
    }
    /// Bytes biased toward SSE/JSON punctuation so mutations land in
    /// interesting places instead of pure noise.
    fn soup(&mut self, max: usize) -> Vec<u8> {
        const ALPHABET: &[u8] =
            b"data:event:{}[]\",0123456789\n\r :DONEtruefalsn\\/\xc3\xa9\xff\xfe";
        let len = self.below(max);
        (0..len)
            .map(|_| ALPHABET[self.below(ALPHABET.len())])
            .collect()
    }
    fn mutate(&mut self, base: &[u8]) -> Vec<u8> {
        let mut out = base.to_vec();
        for _ in 0..=self.below(8) {
            if out.is_empty() {
                break;
            }
            let i = self.below(out.len());
            match self.below(3) {
                0 => out[i] = self.next() as u8,
                1 => out.insert(i, self.next() as u8),
                _ => {
                    out.remove(i);
                }
            }
        }
        out
    }
    fn chunk_sizes(&mut self, total: usize) -> Vec<usize> {
        let mut sizes = Vec::new();
        let mut left = total;
        while left > 0 {
            let n = 1 + self.below(37);
            sizes.push(n.min(left));
            left = left.saturating_sub(n);
        }
        sizes
    }
}

const VALID_SSE: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"héllo \"}}]}\n\n\
data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\"}}]}}]}\n\n\
data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"a.txt\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n\
data: [DONE]\n\n";

fn feed_in_chunks(payload: &[u8], sizes: &[usize]) -> (Vec<StreamEvent>, String) {
    let mut parser = SseStreamParser::new();
    let mut events = Vec::new();
    let mut offset = 0;
    for &size in sizes {
        let end = (offset + size).min(payload.len());
        events.extend(parser.feed_bytes(&payload[offset..end]).unwrap());
        offset = end;
    }
    if offset < payload.len() {
        events.extend(parser.feed_bytes(&payload[offset..]).unwrap());
    }
    let (flushed, result) = parser.finish_with_events();
    events.extend(flushed);
    let summary = match result {
        Ok(msg) => format!("ok:{}:{:?}", msg.content, msg.tool_calls),
        Err(e) => format!("err:{e}"),
    };
    (events, summary)
}

#[test]
fn fuzz_sse_random_and_mutated_never_panics_one_terminal() {
    let mut rng = Rng::new(0x5eed_0001);
    for i in 0..4000 {
        let payload = match i % 3 {
            0 => rng.bytes(512),
            1 => rng.soup(512),
            _ => rng.mutate(VALID_SSE.as_bytes()),
        };
        let sizes = rng.chunk_sizes(payload.len());
        let (events, _summary) = feed_in_chunks(&payload, &sizes);
        let terminals = events.iter().filter(|e| e.is_terminal()).count();
        assert!(terminals <= 1, "iter {i}: {terminals} terminal events");
    }
}

#[test]
fn fuzz_sse_chunking_does_not_change_result() {
    let mut rng = Rng::new(0x5eed_0002);
    for i in 0..500 {
        let payload = if i % 2 == 0 {
            VALID_SSE.as_bytes().to_vec()
        } else {
            rng.mutate(VALID_SSE.as_bytes())
        };
        let (whole_events, whole) = feed_in_chunks(&payload, &[payload.len().max(1)]);
        let sizes = rng.chunk_sizes(payload.len());
        let (chunked_events, chunked) = feed_in_chunks(&payload, &sizes);
        assert_eq!(whole, chunked, "iter {i}: message differs by chunking");
        assert_eq!(
            format!("{whole_events:?}"),
            format!("{chunked_events:?}"),
            "iter {i}: events differ by chunking"
        );
    }
}

#[test]
fn sse_oversized_line_and_stream_trip_caps() {
    let mut parser = SseStreamParser::new();
    let big_line = vec![b'x'; MAX_SSE_LINE_BYTES + 1];
    let events = parser.feed_bytes(&big_line).unwrap();
    assert!(matches!(events.last(), Some(StreamEvent::Error(_))));
    assert!(parser.is_terminal());
    // Feeding after terminal is a no-op, not a panic or second error.
    assert!(parser.feed_bytes(b"data: [DONE]\n\n").unwrap().is_empty());

    let (events, result) = parse_sse_events(&"data: {}\n".repeat(10));
    assert!(result.is_ok());
    assert_eq!(events.iter().filter(|e| e.is_terminal()).count(), 1);
}

#[test]
fn fuzz_lsp_framer_random_and_mutated() {
    let valid =
        crate::lsp::encode_message(&json!({"jsonrpc": "2.0", "id": 1, "result": {"a": [1, 2, 3]}}));
    let mut rng = Rng::new(0x5eed_0003);
    for i in 0..4000 {
        let payload = match i % 3 {
            0 => rng.bytes(256),
            1 => rng.soup(256),
            _ => rng.mutate(&valid),
        };
        let mut framer = LspFramer::new();
        let mut offset = 0;
        for size in rng.chunk_sizes(payload.len()) {
            let end = (offset + size).min(payload.len());
            // Err is fine (bad framing); panic is not. Once it errors
            // the stream is dead, like the real client treats it.
            if framer.feed(&payload[offset..end]).is_err() {
                break;
            }
            offset = end;
        }
    }
}

#[test]
fn lsp_oversized_content_length_rejected_not_allocated() {
    let mut framer = LspFramer::new();
    let header = format!(
        "Content-Length: {}\r\n\r\n",
        crate::lsp::MAX_LSP_MESSAGE_BYTES + 1
    );
    assert!(framer.feed(header.as_bytes()).is_err());
    // Overflow-sized length: parse fails or cap trips, never wraps.
    let mut framer = LspFramer::new();
    assert!(framer
        .feed(b"Content-Length: 18446744073709551615\r\n\r\n{}")
        .is_err());
    // Endless header with no terminator trips the header cap.
    let mut framer = LspFramer::new();
    assert!(framer
        .feed(&vec![b'x'; crate::lsp::MAX_LSP_HEADER_BYTES + 1])
        .is_err());
}

#[test]
fn fuzz_mcp_tool_info_names_and_results() {
    let mut rng = Rng::new(0x5eed_0004);
    for _ in 0..4000 {
        let value: Value = serde_json::from_slice(&rng.soup(200)).unwrap_or(Value::Null);
        let _ = McpToolInfo::from_value(&value);
        let _ = format_tool_result(&value);

        let server = String::from_utf8_lossy(&rng.bytes(80)).into_owned();
        let tool = String::from_utf8_lossy(&rng.bytes(80)).into_owned();
        let name = namespaced_tool_name(&server, &tool);
        assert!(name.len() <= 64, "name too long: {name}");
        assert!(
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "non-provider-safe chars in {name}"
        );
        assert_eq!(name, namespaced_tool_name(&server, &tool), "not stable");
    }
}

#[test]
fn fuzz_oauth_callback_and_web_parsers() {
    let mut rng = Rng::new(0x5eed_0005);
    for _ in 0..4000 {
        let text = String::from_utf8_lossy(&rng.soup(200)).into_owned();
        let _ = crate::oauth::parse_callback(&text, "expected-state");
        let _ = crate::web::validate_url(&text);
        let _ = crate::web::html_to_text(&text);
        let _ = crate::web::decode_entities(&text);
        let _ = crate::web::parse_duckduckgo_html(&text, 5);
        let encoded = crate::web::percent_encode(&text);
        assert!(encoded.is_ascii());
    }
    // Wrong state must never yield a code, whatever else parses.
    assert!(
        crate::oauth::parse_callback("/callback?code=abc&state=wrong", "expected-state").is_err()
    );
}

#[test]
fn provider_client_debug_never_prints_key() {
    let client = crate::provider::OpenAiClient::new(
        "https://api.example.com/v1",
        Some("sk-secret-value".to_string()),
    );
    let shown = format!("{client:?}");
    assert!(!shown.contains("sk-secret-value"), "key leaked: {shown}");
    assert!(shown.contains("has_api_key: true"));
}
