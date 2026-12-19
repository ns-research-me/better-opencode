/* Round 257 MCP listChanged auto-refresh (OpenCode
 * parity row 11): a tools/resources/prompts
 * list_changed notification re-lists its catalog —
 * coalesced per drained batch, capability-gated,
 * list calls only, a failed re-list keeps the old
 * snapshot. Desktop polling widened from
 * subscribed-only to every connected server;
 * round 258 polling continues in the background.
 * Refreshed tools apply
 * from the next turn and still pass the permission
 * gate. Core behaviour is Rust-tested; here the
 * copy contracts across core, CLI, shell, UI and
 * DEMO are pinned (Tauri shell uncompiled on this
 * VM — webkit2gtk/gtk).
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
const shell = read("src-tauri/src/main.rs");
const checks = read("scripts/check-ui.mjs");

test("core contract: coalesced, gated, failure keeps old", () => {
  assert.match(core, /McpListChangedPlan::from_notifications/);
  assert.match(core, /refresh_catalogs/);
  assert.match(core, /refresh_for_notifications/);
  assert.match(core, /list_changed_plan_coalesces_and_gates_on_capability/);
  assert.match(core, /list_changed_refresh_relists_once_and_applies/);
  assert.match(core, /list_changed_refresh_failure_keeps_old_catalog/);
  /* List calls only — refresh never executes. */
  assert.match(core, /nothing is called, read or executed/);
});

test("shell + CLI: apply under lock, identity-checked, reported", () => {
  assert.match(shell, /refresh_catalogs\(plan\)/);
  assert.match(shell, /Arc::ptr_eq\(connection\.server\.client\(\), &client\)/);
  assert.match(shell, /apply_catalog_refresh/);
  assert.match(shell, /refresh_failed/);
  assert.match(cli, /auto-refreshed \{label\} catalog/);
  assert.match(cli, /refreshed_catalogs/);
});

test("UI + DEMO copy: boundary stated, simulated labelled", () => {
  assert.match(app, /list_changed notification auto-refreshes the named catalog/);
  assert.match(app, /polling continues in the/);
  assert.match(app, /refreshed tools apply from the next turn/);
  assert.match(app, /auto-refreshed /);
  assert.match(app, /keeping the previous catalog/);
  /* Polling covers connected, not only subscribed. */
  assert.match(app, /filter\(\(e\) => e\.connected\)/);
  assert.match(checks, /mcp list_changed auto-refresh stated/);
  assert.match(checks, /mcp list_changed refreshed line stated/);
});
