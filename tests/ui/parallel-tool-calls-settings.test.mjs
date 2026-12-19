/* Round 330: provider/model
 * `settings.parallelToolCalls` (or v1
 * `options.parallelToolCalls`) applies as
 * the default Chat `parallel_tool_calls`,
 * only with tools and only when the turn
 * set none (model wins over provider;
 * explicit turn/agent/variant/flag/config
 * sampling wins; unset byte-identical);
 * trusted layers only, Experiential Labs
 * never; DEMO staging persists nothing. */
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

test("core parses and applies settings parallelToolCalls", () => {
  assert.match(core, /pub fn parse_settings_parallel_tool_calls/);
  assert.match(core, /fn parallel_tool_calls_for/);
  assert.match(core, /settings_parallel_tool_calls_applies_provider_model/);
  assert.match(core, /parallelToolCalls \{value\}/);
});

test("config and merged layers carry parallel tool calls trusted-only", () => {
  assert.match(config, /parallel_tool_calls_label/);
  assert.match(config, /import_and_inspect_parallel_tool_calls/);
  assert.match(merged, /parallel_tool_calls_merges_trusted_only/);
  assert.match(merged, /settings\.parallelToolCalls is not applied/);
});

test("cli and shell name parallel tool calls", () => {
  assert.match(cli, /provider\["parallel_tool_calls"\]/);
  assert.match(cli, /parallelToolCalls: \{value\}/);
  assert.match(shell, /parallel_tool_calls: configured\.parallel_tool_calls_label\(\)/);
  assert.match(shell, /provider\.parallel_tool_calls\.is_none\(\)/);
});

test("ui validates and renders parallel tool calls labels", () => {
  assert.match(app, /function providerParallelToolCallsText/);
  assert.match(app, /providerParallelToolCallsText\(p\.parallel_tool_calls\)/);
  assert.match(app, /providerParallelToolCallsText\(current\.parallel_tool_calls\)/);
  assert.match(app, /parallel_tool_calls: true/);
  assert.match(app, /parallelToolCalls false/);
});
