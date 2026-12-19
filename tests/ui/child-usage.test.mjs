/* Round 275 child-session usage attribution
 * (OpenCode parity rows 3/40): a subagent step's
 * usage record stays owned by the parent session
 * (kind `subagent`, counted once in library totals)
 * and names the stored child that ran it, so the
 * child scope shows its attributed subset without
 * double-counting parent/library totals. DEMO
 * mirrors the scope over the mock children
 * (labelled, persists nothing); the panel states
 * the subset rule for a child session. Core/CLI
 * behaviour is Rust-tested; here the DEMO/note
 * helpers run for real and the wiring contracts
 * are pinned (Tauri shell uncompiled on this VM —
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
const core = read("crates/core/src/sessions.rs");
const usage = read("crates/core/src/usage.rs");
const subagent = read("crates/core/src/subagent.rs");
const shell = read("src-tauri/src/main.rs");
const checks = read("scripts/check-ui.mjs");

const demoSrc = app.slice(
  app.indexOf("const DEMO_USAGE ="),
  app.indexOf("const DEMO_FILES"));
const noteSrc = app.slice(
  app.indexOf("function usageChildScopeNote"),
  app.indexOf("function renderUsage()"));
const make = new Function(
  demoSrc + "\n" + noteSrc +
  "\nreturn { DEMO_USAGE, demoUsageSummary, usageChildScopeNote };");
const { DEMO_USAGE, demoUsageSummary, usageChildScopeNote } = make();

test("DEMO child scope is the attributed subset, counted once", () => {
  const child = demoUsageSummary("demo-child-1");
  assert.equal(child.session.calls, 2);
  assert.equal(child.session.total_tokens, 24600);
  /* All/library totals do not grow for the child
   * scope: the subset is already inside them. */
  assert.equal(child.all.calls, DEMO_USAGE.all.calls);
  assert.equal(child.all.total_tokens, DEMO_USAGE.all.total_tokens);
  const otherChild = demoUsageSummary("demo-child-2");
  assert.equal(otherChild.session.calls, 0);
  assert.equal(otherChild.all.calls, DEMO_USAGE.all.calls);
  /* Parent and unscoped reads are unchanged. */
  assert.equal(demoUsageSummary("demo-1").session.calls,
    DEMO_USAGE.session.calls);
  assert.equal(demoUsageSummary(null).session.calls,
    DEMO_USAGE.session.calls);
  /* Recent mock row carries the attribution. */
  const row = DEMO_USAGE.recent.find((r) => r.kind === "subagent");
  assert.equal(row.session_id, "demo-1", "parent owns it");
  assert.equal(row.child_session_id, "demo-child-1");
});

test("panel subset note only for a child session", () => {
  assert.match(usageChildScopeNote(true),
    /attributed to it, recorded on the parent/);
  assert.match(usageChildScopeNote(true),
    /do not add parent and child together/);
  assert.equal(usageChildScopeNote(false), "");
  assert.match(app, /usage-child-scope/);
  assert.match(app,
    /usageChildScopeNote\(isChildSession\(activeSession\(\)\)\)/);
  /* Recent rows name the child attribution. */
  assert.match(app, /child session \\u00b7/);
  assert.match(app, /typeof rec\.child_session_id === "string"/);
});

test("core/CLI/shell contract: owner + attribution, validated", () => {
  assert.match(usage, /pub child_session_id: Option<String>/);
  assert.match(usage, /record\.child_session_id\.as_deref\(\) == Some\(want\)/);
  assert.match(core, /pub fn record_usage_attributed/);
  assert.match(core, /is not a subagent child of/);
  assert.match(core, /child_session_id = NULL/);
  assert.match(subagent, /pub child_session_id: Option<String>/);
  assert.match(cli, /record_usage_attributed\(/);
  assert.match(cli, /without child attribution/);
  assert.match(cli, /"child_session_id": r\.child_session_id/);
  assert.match(cli, /subset of the parent\/library totals, counted once/);
  assert.match(shell, /record_usage_priced_attributed/);
  assert.match(checks, /usage child scope stated/);
});
