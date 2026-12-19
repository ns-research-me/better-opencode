//! Micro-benchmarks for the hot parsers (SSE stream, LSP framing).
//! No criterion dependency: std::time, best-of-N, release mode.
//! Run: cargo run --release -p boc-core --example perf_parsers

use std::hint::black_box;
use std::time::{Duration, Instant};

use boc_core::lsp::LspFramer;
use boc_core::provider::{parse_sse_events, SseStreamParser};

fn bench(name: &str, iters: u32, mut f: impl FnMut()) {
    f(); // warm up
    let mut best = Duration::MAX;
    for _ in 0..5 {
        let start = Instant::now();
        for _ in 0..iters {
            f();
        }
        best = best.min(start.elapsed());
    }
    println!("{name:<52} {:>10.2?} / iter", best / iters);
}

/// A realistic long stream: 2,000 text deltas + tool-call fragments.
fn sse_payload() -> String {
    let mut s = String::new();
    for i in 0..2000 {
        s.push_str(&format!(
            "data: {{\"choices\":[{{\"delta\":{{\"content\":\"token {i} \"}}}}]}}\n\n"
        ));
    }
    for i in 0..500 {
        s.push_str(&format!(
            "data: {{\"choices\":[{{\"delta\":{{\"tool_calls\":[{{\"index\":0,\"function\":{{\"arguments\":\"{{\\\"k{i}\\\":{i},\"}}}}]}}}}]}}\n\n"
        ));
    }
    s.push_str("data: [DONE]\n\n");
    s
}

fn main() {
    let payload = sse_payload();
    println!("SSE payload: {} bytes", payload.len());

    bench("sse parse whole payload at once", 50, || {
        let _ = black_box(parse_sse_events(black_box(&payload)));
    });
    bench("sse feed in 64-byte chunks", 20, || {
        let mut p = SseStreamParser::new();
        for chunk in payload.as_bytes().chunks(64) {
            black_box(p.feed_bytes(chunk).unwrap());
        }
        black_box(p.finish().unwrap());
    });
    bench("sse feed line by line", 50, || {
        let mut p = SseStreamParser::new();
        for line in payload.split_inclusive('\n') {
            black_box(p.feed(line).unwrap());
        }
        black_box(p.finish().unwrap());
    });

    // LSP: 1,000 small messages in one feed, and one 1 MiB message
    // split into 1 KiB feeds (the rescan/drain worst case).
    let mut lsp_batch = Vec::new();
    for i in 0..1000 {
        lsp_batch.extend(boc_core::lsp::encode_message(&serde_json::json!({
            "jsonrpc": "2.0", "method": "window/logMessage",
            "params": {"type": 3, "message": format!("hello {i}")},
        })));
    }
    bench("lsp 1000 messages, one feed", 50, || {
        let mut framer = LspFramer::new();
        black_box(framer.feed(black_box(&lsp_batch)).unwrap());
    });
    let big = boc_core::lsp::encode_message(&serde_json::json!({
        "jsonrpc": "2.0", "id": 1,
        "result": {"text": "x".repeat(1024 * 1024)},
    }));
    bench("lsp 1 MiB message, 1 KiB feeds", 20, || {
        let mut framer = LspFramer::new();
        for chunk in big.chunks(1024) {
            black_box(framer.feed(chunk).unwrap());
        }
    });
}
