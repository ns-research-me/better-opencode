/* Round 235 live merged `tool_output` config
 * (OpenCode parity rows 5/6 improve):
 * trusted/user layers merge field-for-field,
 * project config may only lower the limits,
 * every registry tool result (bash tail, the
 * rest head, errors too) is capped, and the
 * full output is never saved. Core behaviour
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
const tools = read("crates/core/src/tools.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const subagent = read("crates/core/src/subagent.rs");
const checks = read("scripts/check-ui.mjs");

test("core: settings, defaults, head/tail cut, registry cap", () => {
  for (const needle of [
    "ToolOutputSettings",
    "DEFAULT_TOOL_OUTPUT_MAX_LINES: usize = 2_000",
    "DEFAULT_TOOL_OUTPUT_MAX_BYTES: usize = 51_200",
    "fn truncate_output",
    "with_tool_output",
    "full output was not saved",
    "tool_output_truncates_head_tail_bytes_and_never_double_notes",
    "registry_applies_tool_output_to_every_tool_and_errors",
  ]) {
    assert.ok(tools.includes(needle), needle);
  }
  assert.ok(subagent.includes("with_tool_output(ctx.tool_output.clone())"));
});

test("core: trusted merge, project tighten-only", () => {
  for (const needle of [
    "parse_tool_output_layer",
    "tighten_tool_output",
    "tool_output_merges_trusted_and_project_only_tightens",
    "project config may only lower tool_output limits",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config key known, get/inspect/import, doctor", () => {
  for (const needle of [
    "tool_output_display_value",
    "tool_output_known_get_inspect_import_and_refuses_wholesale_edit",
    '"tool_output"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("tool_output max_lines"));
});

test("CLI + shell: turns install merged limits, dry-run names them", () => {
  assert.ok(cli.includes("with_tool_output(merged.tool_output.clone())"));
  assert.ok(cli.includes("tool_output max_lines"));
  assert.ok(shell.includes("with_tool_output(merged.tool_output.clone())"));
});

test("UI: DEMO limits, merged row text, scene checks", () => {
  for (const needle of [
    "mergedToolOutputText",
    "project config may only lower tool_output limits",
    "max_lines: 500",
    "full output is not saved",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("tool_output max_lines stated"));
  assert.ok(checks.includes("project tool_output limit stated"));
});
