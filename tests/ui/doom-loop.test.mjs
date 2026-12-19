/* Round 241 `doom_loop` permission guard
 * (OpenCode parity rows 5/6/13 improve): a third
 * identical consecutive tool call is gated as
 * `doom_loop` (default ask) through persisted
 * rules + config/agent overlays; project config
 * cannot switch it off. Core behaviour is
 * Rust-tested; here wiring + DEMO honesty are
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
const agent = read("crates/core/src/agent.rs");
const agents = read("crates/core/src/agents.rs");
const permissions = read("crates/core/src/permissions.rs");
const merged = read("crates/core/src/merged_config.rs");
const checks = read("scripts/check-ui.mjs");

test("core: tracker, threshold, synthetic guard call", () => {
  for (const needle of [
    "DOOM_LOOP_THRESHOLD: usize = 3",
    "DoomLoopTracker",
    "fn doom_loop_call",
    "approve_call_guarded",
    "denied by doom_loop guard",
    "doom_loop_gates_third_identical_call",
    "doom_loop_allow_overlay_and_ask_prompt",
  ]) assert.ok(agent.includes(needle), needle);
});

test("core: scalar-only key, default ask, layer trust", () => {
  assert.ok(agents.includes('"doom_loop" => "doom_loop"'));
  assert.ok(agents.includes("doom_loop_permission_key_applies_scalar_only"));
  assert.ok(agents.includes("non-granular; use allow, ask or deny"));
  assert.ok(permissions.includes('Rule::new("doom_loop", None, Decision::Ask)'));
  assert.ok(merged.includes('"doom_loop": "deny"'));
  assert.ok(merged.includes("a checkout"));
});

test("CLI: help names the guard; gate paths unchanged", () => {
  assert.ok(cli.includes("doom_loop = the repeated-identical-call"));
  assert.ok(cli.includes("turn_permission_overlay"));
});

test("UI: DEMO layer + default rule + merged text", () => {
  for (const needle of [
    '"bash", "web_fetch", "doom_loop"',
    '["doom_loop", "ask"]',
    "doom_loop gates a third identical tool call (default ask)",
    "a project allow cannot switch it off",
  ]) assert.ok(app.includes(needle), needle);
  assert.ok(checks.includes("doom_loop guard stated"));
  assert.ok(checks.includes("doom_loop project limit stated"));
});
