/* Round 290 live merged `subagent_depth`,
 * round 293 native V2
 * `experimental.subagent_depth` (valid wins
 * in-layer, project tighten-only)
 * config (OpenCode parity rows 3/5/6
 * improve): trusted/user layers merge (later
 * wins), project config may only lower it,
 * 0 prevents every subagent launch (task
 * tool unregistered, @agent/command-subtask
 * children refuse before storage/contact),
 * and a depth above 1 warns and caps at 1
 * (nested children not built). Core behaviour
 * is Rust-tested; here wiring + DEMO honesty
 * are pinned (Tauri shell uncompiled on this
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const merged = read("crates/core/src/merged_config.rs");
const subagent = read("crates/core/src/subagent.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: settings, validation, refusal before provider", () => {
  for (const needle of [
    "SubagentDepthSettings",
    "fn parse_subagent_depth_value",
    "subagent_depth_zero_refuses_before_any_provider_call",
    "with_subagent_depth",
    "no subagent may launch",
  ]) {
    assert.ok(subagent.includes(needle), needle);
  }
});

test("core: trusted merge, project only lowers, cap warns", () => {
  for (const needle of [
    "parse_subagent_depth_layer",
    "subagent_depth_merges_trusted_and_project_only_lowers",
    "is not applied beyond",
    "project config may only lower subagent_depth",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config key known, get/inspect/import/set, doctor", () => {
  for (const needle of [
    "subagent_depth_display_value",
    "subagent_depth_known_get_inspect_import_and_set",
    '"subagent_depth"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("subagent_depth"));
});

test("CLI + shell: depth installed, tool gated, mentions refuse", () => {
  assert.ok(cli.includes("with_subagent_depth(merged.subagent_depth.clone())"));
  assert.ok(cli.includes("task tool not offered"));
  assert.ok(cli.includes("subagent_depth 0 (from {})"));
  assert.ok(shell.includes("with_subagent_depth(merged.subagent_depth.clone())"));
  assert.ok(shell.includes("merged.subagent_depth.refusal()"));
  assert.ok(shell.includes("Subagent delegation is off this turn"));
});

test("core: experimental spelling wins, display shows it", () => {
  for (const needle of [
    "experimental_subagent_depth_wins_and_project_only_lowers",
    "experimental.subagent_depth",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
  const policies = read("crates/core/src/policies.rs");
  assert.ok(policies.includes("Round 293"));
  assert.ok(cli.includes("subagent_depth/experimental.subagent_depth"));
});

test("UI: DEMO depth, merged row text, scene checks", () => {
  for (const needle of [
    "mergedSubagentDepthText",
    "project config may only lower subagent_depth",
    "subagent_depth: { configured: 2, effective: 1,",
    "experimental.subagent_depth",
    "nested subagents are not built here",
    "no subagent launches (task tool, @agent mentions",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("subagent depth stated"));
  assert.ok(checks.includes("project subagent depth limit stated"));
});
