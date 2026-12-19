/* Round 24 permission-rules manager: Settings list/revoke/reset,
 * shell commands, DEMO simulation honesty.
 * Static checks in the style of desktop.test.mjs — the Tauri shell
 * cannot compile on the dev VM (no webkit2gtk/gtk dev libraries),
 * so these pin the contract between ui/, src-tauri/ and core.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const html = read("ui/index.html");
const app = read("ui/app.js");
const shell = read("src-tauri/src/main.rs");
const core = read("crates/core/src/permissions.rs");
const cli = read("crates/cli/src/main.rs");

test("settings section: list, add form, reset, honest copy", () => {
  assert.match(html, /id="permission-rules-heading"/);
  assert.match(html, /id="permission-rules-list"/);
  assert.match(html, /id="permission-rule-form"/);
  assert.match(html, /id="reset-permission-rules"/);
  assert.match(html, /audit and revoke/);
  assert.match(html, /Plan mode still refuses/);
  assert.match(html, /boc permissions/);
});

test("ui wiring: invoke names match shell commands, older shell disables", () => {
  for (const cmd of ["list_permission_rules", "set_permission_rule",
                     "remove_permission_rule", "reset_permission_rules"]) {
    assert.ok(app.includes(`invoke("${cmd}"`) || app.includes(`case "${cmd}":`),
      `app.js must call ${cmd}`);
    assert.ok(shell.includes(`fn ${cmd}(`), `shell must define ${cmd}`);
    assert.ok(shell.includes(`${cmd},`), `shell must register ${cmd}`);
  }
  assert.match(app, /isUnknownCommand\(err, "list_permission_rules"\)/);
  assert.match(app, /caps\.permissionRules = false/);
  /* allow * needs an explicit confirm in the UI. */
  assert.match(app, /Allow every tool\?/);
  /* Reset confirms with the custom-rule count. */
  assert.match(app, /Reset permission rules\?/);
});

test("demo simulates and labels itself, persists nothing", () => {
  assert.match(app, /demoPermissionState/);
  assert.match(app, /permissions\.json \(DEMO\)/);
  assert.match(app, /DEMO: simulated, nothing is persisted/);
  assert.match(app, /scene === "permissions"/);
});

test("shell: same file as cli, edits refused mid-turn", () => {
  assert.match(shell, /config_dir\.join\("permissions\.json"\)/);
  assert.doesNotMatch(shell, /(?<!config_)dir\.join\("permissions\.json"\)/);
  assert.match(shell, /fn ensure_no_turn_running/);
  assert.match(shell, /a turn is running — permission rules/);
  /* Tool names normalized to the gate name before storing. */
  assert.match(shell, /gate_tool_name\(&tool\)/);
});

test("core + cli: revoke, reset, explain, validation", () => {
  assert.match(core, /pub fn remove_rule/);
  assert.match(core, /pub fn reset_to_defaults/);
  assert.match(core, /pub fn explain/);
  assert.match(core, /pub fn validate_rule_input/);
  assert.match(cli, /fn permissions_command/);
  assert.match(cli, /boc permissions reset --yes/);
  assert.match(cli, /allow \* lets EVERY tool run without asking/);
});

test("cli round 45: strict args + json on every subcommand", () => {
  /* The parser is the gate: reset on an ununderstood line, a
   * repeated --pattern and a typo'd list are refused by name
   * before anything is written. */
  assert.match(cli, /fn parse_permissions_args/);
  assert.match(cli, /--pattern given twice/);
  assert.match(cli, /refusing to reset on a line that was not understood/);
  assert.match(cli, /"dropped_custom_rules"/);
  assert.match(cli, /"custom_count"/);
  assert.match(cli, /"requested_tool"/);
});
