/* Round 258 MCP background notification polling
 * (OpenCode parity row 11): polling no longer stops
 * when the catalog modal closes — while any server
 * stays connected the UI drains the notification
 * queue every 10s in the background (2s with the
 * catalog open), so watched-resource updates toast
 * and list_changed auto-refresh applies from the
 * next turn without reopening the catalog. The
 * shell poll is a zero-wait drain; only a
 * list_changed triggers list calls, and an
 * in-flight poll is never overlapped. Notifications
 * are shown to the user only, never injected into
 * a session. Tauri shell uncompiled on this VM
 * (webkit2gtk/gtk) — DEMO/UI-tested.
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
const checks = read("scripts/check-ui.mjs");

function slice(start, end) {
  const a = app.indexOf(start);
  const b = app.indexOf(end, a);
  assert.ok(a >= 0 && b > a, `slice ${start}..${end}`);
  return app.slice(a, b);
}
const dueSrc = slice("const MCP_POLL_OPEN_MS",
  "let mcpNotificationTimer");
const pollDue = new Function(dueSrc + "\nreturn mcpNotificationPollDue;")();

test("cadence: 2s open, 10s background, first poll due", () => {
  assert.equal(pollDue(true, 1000, 0), true);
  assert.equal(pollDue(false, 1000, 0), true);
  assert.equal(pollDue(true, 2999, 1000), false);
  assert.equal(pollDue(true, 3000, 1000), true);
  assert.equal(pollDue(false, 3000, 1000), false);
  assert.equal(pollDue(false, 10999, 1000), false);
  assert.equal(pollDue(false, 11000, 1000), true);
});

test("polling survives modal close, stops at last disconnect", () => {
  const poll = slice("function ensureMcpNotificationPolling",
    "async function mcpSubscriptionAction");
  /* No modal-hidden stop: the only clear is the
   * no-connected-servers branch. */
  assert.doesNotMatch(poll, /modal\.hidden \|\| !connected\.length/);
  assert.match(poll, /if \(!connected\.length\) \{/);
  assert.match(poll, /clearInterval\(mcpNotificationTimer\)/);
  assert.match(poll, /mcpNotificationPollDue\(modalOpen/);
  /* An in-flight poll is never overlapped. */
  assert.match(poll, /mcpNotificationPollInFlight/);
  /* Render only when open; toast outcomes when closed. */
  assert.match(poll, /if \(modalOpen\) renderMcp\(\)/);
  assert.match(poll, /if \(!modalOpen\) \{/);
  assert.match(app, /if \(!\$\("mcp-modal"\)\.hidden\) renderMcp\(\);/);
});

test("copy + shell contract: background stated, drain unchanged", () => {
  assert.match(app, /polling continues in the/);
  assert.match(app, /background while a server stays connected \(every 10s/);
  assert.match(app, /with this catalog closed/);
  assert.match(checks, /mcp background polling stated/);
  assert.match(checks, /mcp background cadence stated/);
  /* Shell: same zero-wait drain + policy deny; only
   * the doc comment learned the background cadence. */
  assert.match(shell, /every 10s in the/);
  assert.match(shell, /poll_notifications\(Duration::ZERO\)/);
  assert.match(shell, /mcp_policy_denied\(&state, &live_id\)/);
});
