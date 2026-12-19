/* Rounds 251-252 MCP resource subscriptions
 * (OpenCode parity row 11): a server advertising
 * `resources.subscribe` can be watched for
 * `notifications/resources/updated` from the CLI
 * (251) and the desktop card (252, listed resources
 * only); stdio delivers while idle, streamable HTTP
 * is reply-piggyback only and says so. Core/CLI
 * behaviour is Rust-tested; here the DEMO data and
 * wiring contracts are pinned (Tauri shell
 * uncompiled on this VM — webkit2gtk/gtk).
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

test("DEMO card mirrors the shell DTO, labelled simulated", () => {
  assert.match(app, /supports_resource_subscriptions: m\.id === "filesystem"/);
  assert.match(app, /Resource subscriptions are advertised/);
  assert.match(app, /Subscribe below/);
  assert.match(app, /subscribed_resources: \[\]/);
  assert.match(app, /notification_delivery: m\.id === "filesystem" \? "stdio-idle"/);
  assert.match(app, /scene === "mcp-subscribe"/);
  assert.match(checks, /mcp subscribe card note stated/);
});

test("core contract: capability-gated, honest delivery shapes", () => {
  assert.match(core, /pub async fn subscribe_resource/);
  assert.match(core, /pub async fn unsubscribe_resource/);
  assert.match(core, /pub async fn poll_notifications/);
  assert.match(core, /can_deliver_idle_notifications/);
  assert.match(core, /does not advertise resource subscriptions/);
  assert.match(core, /"resources\/subscribe"/);
  assert.match(core, /stdio_subscription_notifications_mid_request_and_idle/);
  assert.match(core, /http_subscription_notifications_piggyback_only/);
  assert.match(mcp, /pub fn parse_mcp_notification/);
  assert.match(mcp, /parse_mcp_notification_cleans_and_rejects_requests/);
});

test("CLI contract: subscribe watch verb, check reports the capability", () => {
  assert.match(cli, /McpArgs::Subscribe/);
  assert.match(cli, /boc mcp subscribe/);
  assert.match(cli, /--watch only applies to `boc mcp subscribe`/);
  assert.match(cli, /supports_resource_subscriptions/);
  assert.match(cli, /subscriptions: advertised/);
  assert.match(cli, /http-reply-only/);
  assert.match(cli, /mcp_subscribe_against_fake_stdio_server/);
});

test("shell contract: live capability + snapshot on the catalog DTO", () => {
  assert.match(shell, /supports_resource_subscriptions: bool/);
  assert.match(shell, /c\.server\.supports_resource_subscriptions\(\)/);
  assert.match(shell, /subscribed_resources: Vec<String>/);
  assert.match(shell, /notification_delivery: String/);
  assert.match(shell, /notification_delivery_label/);
});

test("desktop contract: subscribe/unsubscribe/poll commands, snapshot-bound", () => {
  assert.match(shell, /async fn mcp_subscribe_resource\(/);
  assert.match(shell, /async fn mcp_unsubscribe_resource\(/);
  assert.match(shell, /async fn mcp_poll_notifications\(/);
  assert.match(shell, /validate_desktop_subscription/);
  assert.match(shell, /mcp_policy_denied/);
  assert.match(shell, /is_for_subscription/);
  /* Params are never forwarded to the UI. */
  assert.doesNotMatch(shell, /struct McpNotificationDto \{[^}]*params/);
  assert.match(app, /case "mcp_subscribe_resource"/);
  assert.match(app, /case "mcp_unsubscribe_resource"/);
  assert.match(app, /case "mcp_poll_notifications"/);
  assert.match(app, /ensureMcpNotificationPolling/);
  assert.match(app, /watched resource updated/);
  assert.match(checks, /mcp subscribe watching stated/);
  assert.match(checks, /mcp subscribe watched update stated/);
});

test("core contract: kind classification + desktop validation", () => {
  assert.match(mcp, /pub enum McpNotificationKind/);
  assert.match(mcp, /pub fn validate_desktop_subscription/);
  assert.match(mcp, /notification_kind_and_subscription_match_are_exact/);
  assert.match(mcp, /desktop_subscription_is_snapshot_bound_and_never_echoes/);
  assert.match(mcp, /"http-reply-only"/);
});
