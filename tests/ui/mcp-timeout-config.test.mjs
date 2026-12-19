/* Round 260 live merged global MCP timeouts
 * (OpenCode parity rows 5/6/10 improve):
 * `mcp.timeout` {startup,catalog,execution} and
 * v1 `experimental.mcp_timeout` merge from
 * trusted/user layers, per-server timeout
 * object/scalar override, project ignored.
 * Core behaviour is Rust-tested; here wiring +
 * DEMO honesty are pinned (Tauri shell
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
const merged = read("crates/core/src/merged_config.rs");
const mcp = read("crates/core/src/mcp.rs");
const client = read("crates/core/src/mcp_client.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: parse, precedence, purpose by method", () => {
  for (const needle of [
    "McpTimeoutSettings",
    "McpTimeoutOverrides",
    "fn parse_mcp_timeouts_root",
    "fn parse_mcp_timeout_object",
    "fn effective_timeouts",
    "mcp_global_and_per_purpose_timeouts_parse_and_resolve",
  ]) {
    assert.ok(mcp.includes(needle), needle);
  }
  assert.ok(client.includes("with_timeouts"));
  assert.ok(client.includes("for_method(method)"));
});

test("core: trusted/user merge, project ignored, not a server", () => {
  for (const needle of [
    "mcp_timeouts_merge_trusted_user_and_project_is_ignored",
    "mcp timeout defaults in project config are ignored",
    "effective_mcp_timeouts",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config key known, get/inspect/import, doctor", () => {
  for (const needle of [
    "mcp_timeout_display_value",
    "mcp_timeout_known_get_inspect_import_and_complex_refusal",
    '"mcp_timeout"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("mcp.timeout"));
});

test("CLI + shell: connects use purpose timeouts", () => {
  assert.ok(cli.includes("with_timeouts(timeouts)"));
  assert.ok(cli.includes("mcp.timeout [startup 45000ms"));
  assert.ok(shell.includes("with_timeouts(timeouts)"));
  assert.ok(shell.includes("effective_timeouts(MCP_TIMEOUT)"));
});

test("UI: DEMO timeouts, merged row text, scene checks", () => {
  for (const needle of [
    "mergedMcpTimeoutsText",
    "project config cannot set MCP timeouts",
    "startup_ms: 45000",
    "per-server timeout overrides matching fields",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("mcp timeout startup stated"));
  assert.ok(checks.includes("project mcp timeout limit stated"));
});
