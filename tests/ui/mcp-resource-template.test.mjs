/* Round 249 MCP resource-template expansion (OpenCode
 * parity row 11): a typed @<server>:<uri> expanding a
 * template from the live resources/templates/list
 * attaches like a listed resource; variable values are
 * confined to their operator's character class, an
 * unexpanded {placeholder} refuses by name, and the
 * desktop @ menu lists templates (pick selects the first
 * placeholder). Core/CLI behaviour is Rust-tested; here
 * the DEMO data and wiring contracts are pinned (Tauri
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
const core = read("crates/core/src/mcp_client.rs");
const mentions = read("crates/core/src/mentions.rs");
const checks = read("scripts/check-ui.mjs");

test("DEMO template mirrors the shell DTO, labelled simulated", () => {
  assert.match(app, /mcp_resource_templates: \[/);
  assert.match(app, /uri_template: "memo:\/\/\{id\}"/);
  assert.match(app, /variables: \["id"\]/);
  assert.match(app, /expands its listed resource template/);
  assert.match(checks, /mcp template mention item/);
});

test("core contract: matcher confines values, variables named", () => {
  assert.match(core, /pub fn uri_matches_resource_template/);
  assert.match(core, /pub fn matching_resource_template/);
  assert.match(core, /pub fn resource_template_variables/);
  assert.match(core, /cannot smuggle/);
  assert.match(core, /resource_template_matching_confines_variable_values/);
  assert.match(mentions, /unexpanded template placeholder/);
});

test("CLI contract: template attach reported, escapes refuse", () => {
  assert.match(cli, /matching_resource_template/);
  assert.match(cli, /no listed template expands to it/);
  assert.match(cli, /unexpanded MCP resource template/);
  assert.match(cli, /"via": if template_match\.is_some\(\)/);
});

test("shell + menu contract: snapshot, DTO, pick selects placeholder", () => {
  assert.match(shell, /resource_templates: Vec<mcp::McpResourceTemplateInfo>/);
  assert.match(shell, /mcp_resource_templates: Vec<McpResourceTemplateListDto>/);
  assert.match(shell, /matching_resource_template/);
  assert.match(app, /kind: "resource-template"/);
  assert.match(app, /state\.mcpResourceTemplates/);
  assert.match(app, /MCP resource template/);
  assert.match(app, /placeholder\.index/);
});
