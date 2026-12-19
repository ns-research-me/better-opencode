/* Round 236 live merged `shell` config
 * (OpenCode parity rows 5/6/23/28 improve):
 * trusted/user layers merge (later wins),
 * project config cannot choose the shell (a
 * shell value is a command to spawn), only
 * known shells with a known one-shot argument
 * style apply, and it drives the bash tool,
 * `!shell` / `boc run`, and new desktop
 * terminal tabs. Core behaviour is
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
const tools = read("crates/core/src/tools.rs");
const escape = read("crates/core/src/shell_escape.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: settings, known shells, argument styles", () => {
  for (const needle of [
    "ShellSettings",
    "KNOWN_SHELLS",
    "fn validate_shell",
    "fn shell_command",
    "run_shell_escape_with_shell",
    "shell_validation_and_command_args",
    "run_with_configured_shell",
  ]) {
    assert.ok(escape.includes(needle), needle);
  }
  assert.ok(tools.includes("with_shell"));
  assert.ok(tools.includes("ctx.shell.shell.as_deref()"));
});

test("core: trusted merge, project ignored", () => {
  for (const needle of [
    "parse_shell_layer",
    "shell_merges_trusted_and_project_is_ignored",
    "shell in project config is ignored",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config key known, get/inspect/set/import, doctor", () => {
  for (const needle of [
    "shell_display_value",
    "shell_known_get_inspect_set_import",
    '"shell"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("shell default (platform)"));
});

test("CLI + shell: turns, run, bang and terminal use merged shell", () => {
  assert.ok(cli.includes("with_shell(merged.shell.clone())"));
  assert.ok(cli.includes("run_shell_escape_with_shell"));
  assert.ok(cli.includes("shell pwsh (from user)"));
  assert.ok(shell.includes("with_shell(merged.shell.clone())"));
  assert.ok(shell.includes("merged.shell.shell.as_deref()"));
});

test("UI: DEMO shell, merged row text, scene checks", () => {
  for (const needle of [
    "mergedShellText",
    "project config cannot set shell",
    'shell: { shell: "pwsh", source: "user" }',
    "runs the bash tool, !shell and new terminal tabs",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("shell stated"));
  assert.ok(checks.includes("project shell limit stated"));
});
