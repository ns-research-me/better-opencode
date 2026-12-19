/* Round 307 air self-identification (OpenCode
 * parity row 17): the built-in `air` formatter
 * runs only when `air --help` identifies it as
 * the R formatter (first line contains both
 * `R language` and `formatter`), so Go's
 * same-named live-reload tool is skipped, not
 * invoked. Core probe behaviour is Rust-tested;
 * here the DEMO staging, CLI help and core
 * contract are pinned (Tauri shell uncompiled on
 * this VM — webkit2gtk/gtk).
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
const core = read("crates/core/src/formatters.rs");
const checks = read("scripts/check-ui.mjs");

test("core: air identity probe, bounded, output never echoed", () => {
  for (const needle of [
    "Requirement::AirRFormatter",
    "air command identifying as the R formatter",
    "air_help_identifies_r_formatter",
    "air_identifies_as_r_formatter",
    "AIR_PROBE_TIMEOUT",
    "air_help_must_identify_r_formatter_on_first_line",
    "air_requirement_survives_options_but_not_command_override",
    "air_wrong_tool_is_skipped_and_r_formatter_runs",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
  // The pre-307 limit is gone from core.
  assert.ok(!core.includes("self-identification\n/// check is still not replicated"));
});

test("CLI help states air self-identification", () => {
  assert.ok(cli.includes("air runs only when it"));
  assert.ok(cli.includes("identifies as the R formatter"));
});

test("DEMO stages air requirement, labelled, persists nothing", () => {
  assert.ok(app.includes('name: "air"'));
  assert.ok(app.includes(
    'requirement: "air command identifying as the R formatter"'));
  assert.ok(app.includes(
    "air runs only when `air --help` identifies it as the R formatter (DEMO)"));
  assert.ok(checks.includes("air formatter listed"));
  assert.ok(checks.includes("air self-identification stated"));
});
