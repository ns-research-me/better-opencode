/* Round 256 MCP idle-stream reconnect /
 * Last-Event-ID resumability (OpenCode parity
 * row 11): an accepted streamable-HTTP idle GET
 * stream that later closes is reopened with
 * bounded backoff, the server's retry: hint as a
 * floor, and Last-Event-ID carrying the last
 * validated SSE id:. A refused first GET is never
 * retried, shutdown never reconnects, and the
 * delivery label drops to reply-only while
 * reconnecting. Core behaviour is Rust-tested
 * against a concurrent mock; here the copy
 * contracts across core, CLI, UI and DEMO are
 * pinned (Tauri shell uncompiled on this VM —
 * webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/mcp_client.rs");
const checks = read("scripts/check-ui.mjs");

test("core contract: bounded reconnect, validated id, honest label", () => {
  assert.match(core, /run_idle_stream/);
  assert.match(core, /sse_event_meta/);
  assert.match(core, /idle_reconnect_delay/);
  assert.match(core, /MAX_IDLE_RECONNECT_FAILURES: u32 = 5/);
  assert.match(core, /"Last-Event-ID"/);
  assert.match(core, /http_idle_stream_reconnects_with_last_event_id/);
  assert.match(core, /sse_event_meta_validates_id_and_clamps_retry/);
  /* First-GET refusal never retried; shutdown stops. */
  assert.match(core, /never retried/);
  assert.match(core, /idle_stop/);
  /* Reconnecting is not claimed as idle delivery. */
  assert.match(core, /IdleStreamState::Reconnecting/);
  assert.doesNotMatch(core, /no auto-reconnect/);
});

test("CLI + UI + DEMO copy: reconnect stated, replay not promised", () => {
  assert.match(cli, /reopens with Last-Event-ID/);
  assert.match(cli, /replay is the server's to honour/);
  assert.match(app, /reopens with Last-Event-ID, bounded/);
  assert.match(app, /bounded reconnect, replay is the/);
  assert.match(checks, /mcp subscribe reconnect stated/);
  assert.match(checks, /mcp subscribe bounded reconnect stated/);
});
