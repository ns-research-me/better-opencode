/* Round 237 live merged top-level `tools` config
 * (OpenCode parity rows 5/6 improve): entries
 * merge in layer order (global, OPENCODE_CONFIG,
 * user, then project), last matching entry wins,
 * project config may only disable (a project
 * `true` warns and is ignored), a user/global
 * agent's `tools: true` re-enables for its
 * primary turn, and subagent children keep the
 * global restriction. Core behaviour is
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const merged = read("crates/core/src/merged_config.rs");
const agents = read("crates/core/src/agents.rs");
const subagent = read("crates/core/src/subagent.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: settings, parse, re-enable rules", () => {
  for (const needle of [
    "GlobalToolSettings",
    "GlobalToolEntry",
    "fn parse_tools_json",
    "fn effective_disabled",
    "global_tools_parse_and_agent_reenable_rules",
  ]) {
    assert.ok(agents.includes(needle), needle);
  }
  assert.ok(subagent.includes("with_global_tools"));
  assert.ok(subagent.includes("global_tools_narrow_the_child"));
});

test("core: layer merge, project only disables", () => {
  for (const needle of [
    "parse_tools_layer",
    "tools_merge_layers_and_project_only_disables",
    "true in project config is ignored",
    "project config may only disable tools",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config key known, get/inspect/import, doctor", () => {
  for (const needle of [
    "tools_display_value",
    "tools_known_get_inspect_import_and_complex_refusal",
    '"tools"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("not configured (all tools enabled)"));
});

test("CLI + shell: turns, mentions, children use merged tools", () => {
  assert.ok(cli.includes("validate_agent_tool_conflict(&chat, &merged.tools)"));
  assert.ok(cli.includes("with_global_tools(merged.tools.clone())"));
  assert.ok(cli.includes("tools disabled by config/agent"));
  assert.ok(cli.includes("tools [bash=false (from user)"));
  assert.ok(shell.includes("with_global_tools(merged.tools.clone())"));
  assert.ok(shell.includes("effective_disabled(\"task\", custom_agent.as_ref())"));
});

test("UI: DEMO tools, merged row text, scene checks", () => {
  for (const needle of [
    "mergedToolsText",
    "project config may only disable tools",
    'name: "bash", enabled: false, source: "user"',
    "disabled tools are removed from the turn",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("tools bash stated"));
  assert.ok(checks.includes("project tools limit stated"));
});
