/* Round 223 MCP resources/prompts (OpenCode parity
 * row 11): capability-gated catalog tools in core,
 * `boc mcp check` names/counts, desktop card flags.
 * Core behaviour is Rust-tested; here the wiring and
 * DEMO honesty are pinned as contract (Tauri shell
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
const checks = read("scripts/check-ui.mjs");

test("core: capability-gated, lazy, capped catalog", () => {
  for (const needle of [
    "capability_advertised",
    '"resources/list"',
    '"resources/templates/list"',
    '"resources/read"',
    '"prompts/list"',
    '"prompts/get"',
    "MAX_CATALOG_ENTRIES",
    "Connect stayed lazy",
    "no_catalog_capability_no_catalog_tools_or_requests",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
});

test("core: catalog tools gated like MCP tools, never read-only", () => {
  assert.ok(core.includes("McpCatalogTool"));
  assert.ok(core.includes("list_resources"));
  assert.ok(core.includes("read_resource"));
  assert.ok(core.includes("list_prompts"));
  assert.ok(core.includes("get_prompt"));
  assert.ok(core.includes("disambiguated against real"));
  // No read_only opt-in on the catalog tool impl.
  const impl = core.slice(core.indexOf("impl Tool for McpCatalogTool"));
  assert.ok(!impl.slice(0, 4000).includes("fn read_only"));
});

test("core: untrusted content, blob omitted, strict args", () => {
  assert.ok(core.includes("server-supplied untrusted data"));
  assert.ok(core.includes("binary content omitted"));
  assert.ok(core.includes("never injected as"));
  assert.ok(core.includes("unknown argument"));
  assert.ok(core.includes("prompt argument values must be strings"));
  assert.ok(core.includes("never echoed in errors"));
});

test("CLI check reports names/counts, never URIs or bodies", () => {
  assert.ok(cli.includes("supports_resources"));
  assert.ok(cli.includes("resource_templates"));
  assert.ok(cli.includes("catalog warning"));
  assert.ok(cli.includes("resource URIs/descriptions and prompt bodies are never shown"));
  assert.ok(cli.includes("no resource read, no prompt fetched"));
});

test("shell DTO carries capability flags only", () => {
  assert.ok(shell.includes("supports_resources: bool"));
  assert.ok(shell.includes("c.server.supports_resources()"));
  assert.ok(shell.includes("c.server.supports_prompts()"));
});

test("DEMO card + scene are labelled simulated", () => {
  assert.ok(app.includes("supports_resources: m.id === \"filesystem\""));
  assert.ok(app.includes("Resources + prompts are also available"));
  assert.ok(app.includes("(DEMO, simulated)"));
  assert.ok(app.includes('scene === "mcp-resources"'));
  assert.ok(checks.includes("mcp-resources scene is DEMO-labelled"));
  assert.ok(checks.includes("catalog tools named on card"));
});
