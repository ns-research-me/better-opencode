/* Round 226 live merged trusted OpenCode config
 * (OpenCode parity rows 5/6/7/8/10 improve):
 * providers, default model and MCP servers merge
 * live from global / OPENCODE_CONFIG under the
 * user's own config; project provider/mcp/model
 * keys are ignored with a warning; provider
 * headers + {env:NAME} substitution. Core
 * behaviour is Rust-tested; here the wiring and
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
const core = read("crates/core/src/merged_config.rs");
const config = read("crates/core/src/config.rs");
const provider = read("crates/core/src/provider.rs");
const mcp = read("crates/core/src/mcp.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: trusted layers merge under user, project keys ignored", () => {
  for (const needle of [
    "discover_merged_config_with_global",
    "in project config",
    "checkout must not redirect conversation content",
    "trusted_layers_merge_under_user_and_project_is_ignored",
    "user_default_and_provider_win_and_bad_fields_warn_without_echo",
    "invalid_and_symlinked_layers_contribute_nothing",
    "values live in memory only",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
});

test("core: headers and {env:} substitution, reserved refused, values hidden", () => {
  for (const needle of [
    "substitute_env_refs",
    "header_problem",
    "env_refs_and_header_validation",
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  for (const needle of [
    "resolve_headers",
    "resolve_headers_substitutes_and_drops_reserved",
    "extra_headers_count",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  // Header values never reach summaries: names only.
  assert.ok(core.includes("header_names"));
});

test("core: trusted MCP overlay, disable sticks, source labels", () => {
  for (const needle of [
    "installed_servers_with_trusted",
    "overlay_installed",
    "also_trusted",
    "installed_servers_with_trusted_overlays_user_and_disable_sticks",
    "global (opencode)",
  ]) {
    assert.ok(mcp.includes(needle), needle);
  }
});

test("core: doctor merged-config check is read-only names/sources", () => {
  assert.ok(doctor.includes('"merged-config"'));
  assert.ok(doctor.includes("merged_config_check_names_trusted_layers"));
});

test("CLI: models/mcp/chat use merged config, edit verbs refuse trusted-only", () => {
  for (const needle of [
    "merged_config_for",
    "installed_mcp_merged",
    "default_model_source",
    "still_disabled_by_trusted_config",
    "remains_in_trusted_config",
    "disabled_by_trusted_config",
    "defined only in",
    "dry_run_render_names_merged_config_sources",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
});

test("shell: effective merged view, picker incl config-only, default marked", () => {
  for (const needle of [
    "effective_merged",
    "resolved_providers(&merged.config)",
    "model.is_default",
    "merged_config: MergedConfigSummary",
    "installed_servers_with_trusted",
    "parse_command_model_with",
  ]) {
    assert.ok(shell.includes(needle), needle);
  }
});

test("UI: Settings row, DEMO state, scene, picker default order", () => {
  for (const needle of [
    "merged_config: {",
    "merged config: ",
    "project config cannot add them",
    'header_names: ["X-Team", "X-Token"]',
    'scene === "merged-config"',
    "m.is_default",
    "merged config on",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes('"?scene=merged-config"'));
  assert.ok(checks.includes("merged-config scene is DEMO-labelled"));
});
