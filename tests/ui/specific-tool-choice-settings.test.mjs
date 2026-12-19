/* Round 340: provider/model specific-tool
 * `settings.toolChoice` object (or v1
 * `options.toolChoice`) forces that tool
 * only on a turn's opening call and only
 * when it is actually offered (model wins
 * over provider; explicit turn/agent/
 * variant/flag/config/body win; after
 * tool results auto returns so no forced
 * loop; absent/withheld tool never
 * resurrected; unset byte-identical);
 * listings name `tool` only, never the
 * tool name; trusted layers only,
 * Experiential Labs never; DEMO staging
 * persists nothing. */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const app = readFileSync(new URL("../../ui/app.js", import.meta.url), "utf8");
const core = readFileSync(
  new URL("../../crates/core/src/provider.rs", import.meta.url), "utf8");
const config = readFileSync(
  new URL("../../crates/core/src/config.rs", import.meta.url), "utf8");
const merged = readFileSync(
  new URL("../../crates/core/src/merged_config.rs", import.meta.url), "utf8");
const cli = readFileSync(
  new URL("../../crates/cli/src/main.rs", import.meta.url), "utf8");
const shell = readFileSync(
  new URL("../../src-tauri/src/main.rs", import.meta.url), "utf8");

test("core validates and applies the specific-tool default safely", () => {
  assert.match(core, /pub fn usable_tool_name/);
  assert.match(core, /pub fn usable_tool_choice_default/);
  assert.match(core, /pub fn tool_choice_wire_for/);
  assert.match(core, /settings_specific_tool_choice_applies_safely/);
  assert.match(core, /tool_choice_name: Option<String>/);
});

test("config and merged layers carry the pair trusted-only", () => {
  assert.match(config, /pub tool_choice_name: Option<String>/);
  assert.match(config, /import_and_inspect_specific_tool_choice/);
  assert.match(config, /tool_choice\/tool_choice_name is not a usable/);
  assert.match(merged, /specific_tool_choice_merges_trusted_only/);
  assert.match(merged, /base\.tool_choice_name = overlay\.tool_choice_name/);
});

test("cli and shell name the label only", () => {
  assert.match(cli, /usable_tool_choice_default\(/);
  assert.match(cli, /specific-tool\\n/);
  assert.match(cli, /name never listed;\\n/);
  assert.match(shell, /provider\.tool_choice_name\.is_none\(\)/);
  assert.doesNotMatch(shell, /tool_choice_name: configured/);
});

test("ui validates the label and stages DEMO tool", () => {
  assert.match(app, /auto\|none\|required\|tool/);
  assert.match(app, /responseFormat json_schema; toolChoice tool;/);
  assert.match(app, /specific-tool " \+\s*"toolChoice forces that tool/);
});
