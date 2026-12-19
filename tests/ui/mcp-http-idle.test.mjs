/* Round 254 HTTP MCP idle GET stream (OpenCode
 * parity row 11): after initialize, streamable HTTP
 * opens the spec's optional GET stream; a server
 * that accepts it delivers notifications while
 * idle, a refusal/close leaves honest reply-only
 * delivery. Core behaviour is Rust-tested against a
 * concurrent mock; here the label/copy contracts
 * across core, CLI, shell and UI are pinned (Tauri
 * shell uncompiled on this VM — webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/mcp_client.rs");
const mcp = read("crates/core/src/mcp.rs");
const checks = read("scripts/check-ui.mjs");

test("core contract: idle GET stream, honest fallback", () => {
  assert.match(core, /async fn start_idle_notifications/);
  assert.match(core, /open_idle_stream/);
  assert.match(core, /http_idle_stream_delivers_while_idle/);
  assert.match(core, /sse_event_end_finds_blank_line_boundaries/);
  assert.match(core, /"http-idle-stream"/);
  assert.match(mcp, /"http-idle-stream"/);
  /* Refusal never fails connect; reconnect is
   * bounded (round 256), never unbounded. */
  assert.match(core, /MAX_IDLE_RECONNECT_FAILURES/);
  assert.match(core, /Last-Event-ID/);
  assert.match(core, /reply-piggyback-only/);
});

test("CLI contract: delivery label in subscribe + check", () => {
  assert.match(cli, /notification_delivery_label\(\)/);
  assert.match(cli, /"http-idle-stream"/);
  assert.match(cli, /"notification_delivery": r\.notification_delivery/);
  assert.match(cli, /notifications: \{delivery\}/);
});

test("shell + UI contract: label stated, never upgraded", () => {
  assert.match(shell, /c\.server\.notification_delivery_label\(\)/);
  assert.match(shell, /client\.notification_delivery_label\(\)/);
  assert.match(app, /notification_delivery === "http-idle-stream"/);
  assert.match(app, /idle GET stream is open/);
  assert.match(app, /did not open an idle GET stream/);
  assert.match(checks, /mcp subscribe http idle stream stated/);
});
