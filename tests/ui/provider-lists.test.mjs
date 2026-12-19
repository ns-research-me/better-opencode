/* Round 227 disabled/enabled providers + MCP
 * timeout/headers (OpenCode parity rows 5/6/7/10
 * improve): disabled unions, allowlist intersects,
 * project tightens only, disabled wins; MCP extra
 * headers are sent and a configured timeout bounds
 * requests. Core behaviour is Rust-tested; here
 * the list-text helper runs for real and the
 * shell/CLI wiring is pinned as contract (Tauri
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
const core = read("crates/core/src/merged_config.rs");
const config = read("crates/core/src/config.rs");
const mcp = read("crates/core/src/mcp.rs");
const client = read("crates/core/src/mcp_client.rs");
const checks = read("scripts/check-ui.mjs");

const slice = (from, to) => app.slice(app.indexOf(from), app.indexOf(to));
const listsSrc = slice("function mergedProviderListsText", "function renderProjectContext");
const mergedProviderListsText = new Function(
  listsSrc + "\nreturn mergedProviderListsText;")();

test("list text: disabled, allowlist, empty intersection, none", () => {
  assert.equal(
    mergedProviderListsText({ disabled_providers: ["openrouter"], enabled_providers: null }),
    "disabled providers: openrouter · enabled providers: no allowlist");
  assert.equal(
    mergedProviderListsText({ disabled_providers: [], enabled_providers: ["inferway", "acme"] }),
    "disabled providers: none · enabled providers: inferway, acme (allowlist)");
  assert.ok(
    mergedProviderListsText({ disabled_providers: [], enabled_providers: [] })
      .includes("none (allowlist shares no provider)"));
  assert.ok(mergedProviderListsText(null).includes("no allowlist"));
});

test("core: lists union/intersect/project-tighten, MCP timeout/headers", () => {
  for (const needle of [
    "provider_lists_union_intersect_and_project_tightens",
    "disabled unions",
    "enabled intersects",
    "share no provider",
  ]) assert.ok(core.includes(needle), needle);
  for (const needle of [
    "provider_disabled_reason",
    "provider_lists_and_mcp_headers_timeout_import_and_inspect",
    "mcp_header_problem",
    "mcp_timeout_problem",
  ]) assert.ok(config.includes(needle), needle);
  for (const needle of [
    "mcp_timeout_and_headers_parse_problem_and_overlay",
    "extra_headers",
    "effective_timeout",
  ]) assert.ok(mcp.includes(needle), needle);
  assert.ok(client.includes("http_extra_headers_are_sent_and_reserved_refuse"));
  assert.ok(client.includes("with_headers"));
});

test("CLI + shell: refusal, picker exclusion, MCP options applied", () => {
  for (const needle of [
    "disabled_provider_refuses_and_models_and_mcp_listing_mark_it",
    "timeout_explicit",
    "header_names",
    "timeout_ms",
  ]) assert.ok(cli.includes(needle), needle);
  for (const needle of [
    "provider_disabled_reason_in",
    "installed_mcp_entry",
    "provider_enabled(&resolved.preset.id)",
    "extra_headers()",
    "effective_timeouts(MCP_TIMEOUT)",
  ]) assert.ok(shell.includes(needle), needle);
});

test("UI: DEMO lists, MCP header/timeout row, scene", () => {
  for (const needle of [
    'disabled_providers: ["legacy-provider"]',
    "enabled_providers: null",
    "timeout_ms: 5000",
    'scene === "provider-lists"',
    "mergedProviderListsText(merged)",
    "only disable ",
  ]) assert.ok(app.includes(needle), needle);
  assert.ok(checks.includes('"?scene=provider-lists"'));
  assert.ok(checks.includes("provider-lists scene is DEMO-labelled"));
});
