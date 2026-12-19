/* Round 228 top-level config `permission`
 * (OpenCode parity rows 5/6/13 improve): trusted/
 * user layers may loosen, project tightens only,
 * a restriction in any layer sticks, deny beats
 * --yes, patterns never shown. Core behaviour is
 * Rust-tested; here the text helper runs for real
 * and the shell/CLI wiring is pinned as contract
 * (Tauri shell uncompiled on this VM —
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
const core = read("crates/core/src/merged_config.rs");
const config = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

const slice = (from, to) => app.slice(app.indexOf(from), app.indexOf(to));
const helperSrc = slice("function mergedPermissionText", "function renderProjectContext");
const mergedPermissionText = new Function(
  helperSrc + "\nreturn mergedPermissionText;")();

test("permission text: layers, trust, none", () => {
  assert.equal(mergedPermissionText(null), "config permission/permissions: none");
  assert.equal(mergedPermissionText({ permission_layers: [] }),
    "config permission/permissions: none");
  const text = mergedPermissionText({ permission_layers: [
    { source: "global (opencode)", tools: ["bash", "web_fetch"],
      rules: 3, can_loosen: true },
    { source: "project (opencode.json)", tools: ["edit"],
      rules: 1, can_loosen: false },
  ] });
  assert.ok(text.includes(
    "global (opencode) (3 rule(s) for bash, web_fetch; may loosen)"), text);
  assert.ok(text.includes(
    "project (opencode.json) (1 rule(s) for edit; tighten only)"), text);
  assert.ok(text.includes("deny still refuses under --yes"), text);
});

test("core: layers, trust, restrictions stick, no pattern echo", () => {
  for (const needle of [
    "config_permission_layers_trust_and_restrictions_stick",
    "parse_permission_layer",
    "permission_overlay",
    "tighten only",
  ]) assert.ok(core.includes(needle), needle);
  for (const needle of [
    "permission_import_inspect_get_and_survive_save",
    "permission_display_value",
  ]) assert.ok(config.includes(needle), needle);
});

test("CLI + shell: turn overlay on every gate path", () => {
  for (const needle of [
    "turn_permission_overlay",
    "config_permission_layers",
    "permissions_merged",
    "effective with config permission/permissions layers",
  ]) assert.ok(cli.includes(needle), needle);
  for (const needle of [
    "turn_permission_overlay",
    "config_permission_overlay",
  ]) assert.ok(shell.includes(needle), needle);
});

test("UI: DEMO layers, merged row, scene", () => {
  for (const needle of [
    "permission_layers: [",
    'scene === "config-permission"',
    "mergedPermissionText(merged)",
    "patterns are not shown",
  ]) assert.ok(app.includes(needle), needle);
  assert.ok(checks.includes('"?scene=config-permission"'));
  assert.ok(checks.includes("config-permission scene is DEMO-labelled"));
});

test("round 294: native V2 permissions array pinned", () => {
  for (const needle of [
    "parse_permissions_array_json",
    "permission+permissions",
  ]) assert.ok(core.includes(needle), needle);
  for (const needle of [
    "permissions_display_value",
    "pub permissions: Option<Value>",
  ]) assert.ok(config.includes(needle), needle);
  assert.ok(app.includes('source: "global (opencode), permissions"'));
});
