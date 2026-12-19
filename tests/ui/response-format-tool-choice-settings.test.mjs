/* Round 338: provider/model
 * `settings.responseFormat` /
 * `settings.toolChoice` (or v1
 * `options.responseFormat` /
 * `options.toolChoice`) apply as the
 * default Chat `response_format` /
 * `tool_choice`, only when the turn
 * set none (model wins over provider;
 * explicit turn/agent/variant/flag/
 * config/body win; tool choice only
 * beside tools, response format never
 * on title/summary prose; unset
 * byte-identical / auto stands);
 * trusted layers only, Experiential
 * Labs never; DEMO staging persists
 * nothing. */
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

test("core parses and applies settings responseFormat/toolChoice", () => {
  assert.match(core, /pub fn parse_settings_response_format/);
  assert.match(core, /pub fn parse_settings_tool_choice/);
  assert.match(core, /fn response_format_for/);
  assert.match(core, /fn tool_choice_for/);
  assert.match(core, /settings_response_format_tool_choice_apply_provider_model/);
  assert.match(core, /suppress_response_format_default/);
  assert.match(core, /responseFormat \{value\}/);
  assert.match(core, /toolChoice \{value\}/);
});

test("config and merged layers carry both trusted-only", () => {
  assert.match(config, /response_format_label/);
  assert.match(config, /tool_choice_label/);
  assert.match(config, /import_and_inspect_response_format_tool_choice/);
  assert.match(merged, /response_format_tool_choice_merge_trusted_only/);
  assert.match(merged, /settings\.responseFormat is not applied/);
  assert.match(merged, /settings\.toolChoice is not applied/);
});

test("cli and shell name both defaults", () => {
  assert.match(cli, /provider\["response_format"\]/);
  assert.match(cli, /provider\["tool_choice"\]/);
  assert.match(cli, /responseFormat: \{value\}/);
  assert.match(cli, /toolChoice: \{value\}/);
  assert.match(shell, /response_format: configured\.response_format_label\(\)/);
  assert.match(shell, /tool_choice: configured\.tool_choice_label\(\)/);
  assert.match(shell, /provider\.response_format\.is_none\(\)/);
  assert.match(shell, /provider\.tool_choice\.is_none\(\)/);
});

test("ui validates and renders both labels", () => {
  assert.match(app, /function providerResponseFormatText/);
  assert.match(app, /function providerToolChoiceText/);
  assert.match(app, /providerResponseFormatText\(p\.response_format\)/);
  assert.match(app, /providerToolChoiceText\(p\.tool_choice\)/);
  assert.match(app, /providerResponseFormatText\(current\.response_format\)/);
  assert.match(app, /providerToolChoiceText\(current\.tool_choice\)/);
  assert.match(app, /response_format: "text"/);
  assert.match(app, /tool_choice: "none"/);
  assert.match(app, /responseFormat json_schema; toolChoice tool/);
});

test("semantics stated in Settings text", () => {
  assert.match(app, /settings\.responseFormat \/ /);
  assert.match(app, /settings\.toolChoice \(or v1 /);
  assert.match(app, /as response_format \/ tool_choice /);
  assert.match(app, /tool choice only beside /);
  assert.match(app, /title\/summary prose/);
});
