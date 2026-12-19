/* Round 320: provider/model
 * `settings.reasoningEffort` applies as the
 * default wire `reasoning_effort` (model beats
 * provider; turn/variant/body win; unset
 * byte-identical); trusted layers only,
 * Experiential Labs never, reasoningSummary
 * and other settings warn not applied; DEMO
 * staging persists nothing. */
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

test("core parses and applies settings reasoningEffort", () => {
  assert.match(core, /pub fn usable_reasoning_effort/);
  assert.match(core, /pub fn parse_settings_reasoning_effort/);
  assert.match(core, /fn reasoning_effort_for/);
  assert.match(core, /settings_reasoning_effort_applies_provider_model/);
});

test("config and merged layers carry reasoning effort", () => {
  assert.match(config, /reasoning_effort_label/);
  assert.match(config, /import_and_inspect_reasoning_effort/);
  assert.match(merged, /reasoning_effort_merges_trusted_only/);
  assert.match(merged, /settings\.reasoningEffort is not applied/);
});

test("cli and shell name reasoning effort", () => {
  assert.match(cli, /provider\["reasoning_effort"\]/);
  assert.match(cli, /reasoningEffort: \{effort\}/);
  assert.match(shell, /reasoning_effort: configured\.reasoning_effort_label\(\)/);
  assert.match(shell, /provider\.reasoning_effort\.is_none\(\)/);
});

test("ui validates and renders reasoning effort labels", () => {
  assert.match(app, /function providerReasoningEffortText/);
  assert.match(app, /providerReasoningEffortText\(p\.reasoning_effort\)/);
  assert.match(app, /providerReasoningEffortText\(current\.reasoning_effort\)/);
  assert.match(app, /reasoning_effort: "medium"/);
  assert.match(app, /reasoningEffort high/);
});
