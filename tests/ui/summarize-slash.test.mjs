/* Round 270 session summary: /summarize [show] —
 * the hidden summary agent's job, explicit only
 * (never automatic per turn, so no surprise billed
 * call). Bare generates + stores via the shell's
 * summarize_session; show prints the stored summary
 * and contacts nothing. Parser and runner exercised
 * for real; wiring is static contract; the DEMO
 * scene exercises the real handler in check-ui.mjs.
 * Shell still uncompiled on this VM (webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("function parseSummarizeSlash"),
  app.indexOf("// ---------------------------------------------------------------- built-in slash commands"));

function harness(opts = {}) {
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    activeSessionId: opts.noSession ? null : "s1",
  };
  const toasts = [];
  const calls = [];
  const rendered = [];
  const outcome = opts.outcome || {
    generated: true,
    summary: "## Goal\nFix it",
    model: "inferway/qwen/summary-model",
    message_count: 4,
    updated_at_ms: 1,
    stale: !!opts.stale,
    messages_now: opts.stale ? 6 : 4,
  };
  const make = new Function("state", "toast", "DEMO", "invoke",
    "renderMessage",
    helperSrc + "\nreturn { parseSummarizeSlash, runSummarizeSlash };");
  const api = make(state, (msg) => toasts.push(msg), !!opts.demo,
    async (cmd, args) => { calls.push([cmd, args]); return outcome; },
    (role, content) => rendered.push([role, content]));
  return { ...api, state, toasts, calls, rendered };
}

test("bare generates, show/status/report only read", () => {
  const h = harness();
  assert.deepEqual(h.parseSummarizeSlash(""), { show: false });
  for (const arg of ["show", "STATUS", "report"]) {
    assert.deepEqual(h.parseSummarizeSlash(arg), { show: true }, arg);
  }
  const bad = h.parseSummarizeSlash("please summarize this secret");
  assert.match(bad.error, /Usage: \/summarize/);
  assert.ok(!bad.error.includes("secret"), "argument never repeated");
});

test("runner invokes summarize_session and renders the summary", async () => {
  const h = harness();
  assert.equal(await h.runSummarizeSlash(""), true);
  assert.deepEqual(h.calls, [["summarize_session",
    { sessionId: "s1", show: false }]]);
  assert.equal(h.rendered.length, 1);
  assert.match(h.rendered[0][1], /Session summary/);
  assert.match(h.rendered[0][1], /inferway\/qwen\/summary-model/);
  assert.match(h.rendered[0][1], /## Goal/);
  assert.match(h.toasts.join(" "), /generated and stored/);
});

test("show contacts nothing claim and stale is named", async () => {
  const h = harness({ stale: true });
  assert.equal(await h.runSummarizeSlash("show"), true);
  assert.deepEqual(h.calls, [["summarize_session",
    { sessionId: "s1", show: true }]]);
  assert.match(h.rendered[0][1], /stale: the session changed since/);
  assert.match(h.toasts.join(" "), /nothing was contacted/);
});

test("no stored summary, no session and mid-turn refuse", async () => {
  const none = harness({ outcome: { generated: false, summary: null,
    model: null, message_count: null, updated_at_ms: null,
    stale: false, messages_now: 4 } });
  assert.equal(await none.runSummarizeSlash("show"), false);
  assert.match(none.toasts.join(" "), /No stored summary/);
  assert.equal(none.rendered.length, 0);

  const noSession = harness({ noSession: true });
  assert.equal(await noSession.runSummarizeSlash(""), false);
  assert.equal(noSession.calls.length, 0);

  const midTurn = harness({ turnRunning: true });
  assert.equal(await midTurn.runSummarizeSlash(""), false);
  assert.equal(midTurn.calls.length, 0);
  assert.match(midTurn.toasts.join(" "), /Wait for the current turn/);
});

test("DEMO is labelled simulated", async () => {
  const h = harness({ demo: true });
  assert.equal(await h.runSummarizeSlash(""), true);
  assert.match(h.rendered[0][1], /DEMO/);
  assert.match(h.rendered[0][1], /no model contacted/);
});

test("slash, palette, Settings and DEMO wiring", () => {
  assert.ok(app.includes('"summarize"'), "builtin slash list");
  assert.ok(app.includes('case "summarize":'), "dispatch");
  assert.ok(app.includes("Summarize session"), "palette entry");
  assert.ok(app.includes("summary_configured"), "DEMO/Settings DTO");
  assert.ok(app.includes('case "summarize_session":'), "DEMO mock");
  assert.ok(app.includes('scene === "summarize"'), "DEMO scene");
  assert.ok(checks.includes("?scene=summarize"), "check-ui scene");
});
