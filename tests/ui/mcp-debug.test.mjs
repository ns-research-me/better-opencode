/* Round 360 MCP debug (OpenCode parity row 44):
 * `boc mcp debug <id> [--json]` is the offline half of
 * OpenCode's `mcp debug <name>` (debug OAuth connection
 * issues): entry state, structural problem, unapplied
 * notes, OAuth capability, stored sign-in presence,
 * header credential, a verdict and next steps — nothing
 * contacted or spawned, no OAuth started, env/header/arg
 * values never shown, exit 1 only on a problem entry.
 * Core/CLI behaviour is Rust-tested; here the contract
 * is pinned. No desktop/DEMO surface: terminal command.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/mcp.rs");
const completions = read("crates/core/src/completions.rs");

test("core: verdicts, presence only, no probe", () => {
  for (const needle of [
    "pub struct McpDebugReport",
    "pub fn mcp_debug_report",
    '"needs_sign_in"',
    '"sign_in_unknown"',
    '"ready_to_check"',
    "mcp_debug_report_verdicts_and_presence_only",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
});

test("CLI: debug shape, exit rule, help", () => {
  for (const needle of [
    "boc mcp debug [--json] <id>",
    "offline OAuth/connection",
    'report.verdict == "problem"',
    "nothing was contacted or spawned",
    "mcp_debug_args_render_help_and_completions",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
});

test("completions spec carries mcp debug", () => {
  assert.ok(completions.includes('"debug"'));
  assert.ok(completions.includes("Offline OAuth/connection diagnostics"));
});
