/* Round 333: provider/model
 * `settings.frequencyPenalty` /
 * `settings.presencePenalty` (or v1
 * `options.*`) apply as the default Chat
 * penalties, only when the turn set none
 * (model wins over provider field-for-field;
 * explicit turn/agent/variant/flag/config
 * sampling and body penalties win; unset
 * byte-identical); trusted layers only,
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

test("core parses and applies settings penalties", () => {
  assert.match(core, /pub fn parse_settings_frequency_penalty/);
  assert.match(core, /pub fn parse_settings_presence_penalty/);
  assert.match(core, /fn frequency_penalty_for/);
  assert.match(core, /fn presence_penalty_for/);
  assert.match(core, /settings_penalties_apply_provider_model/);
  assert.match(core, /frequencyPenalty \{value\}/);
  assert.match(core, /presencePenalty \{value\}/);
});

test("config and merged layers carry penalties trusted-only", () => {
  assert.match(config, /frequency_penalty_label/);
  assert.match(config, /presence_penalty_label/);
  assert.match(config, /import_and_inspect_penalties/);
  assert.match(merged, /penalties_merge_trusted_only/);
  assert.match(merged, /settings\.frequencyPenalty is not applied/);
  assert.match(merged, /settings\.presencePenalty is not applied/);
});

test("cli and shell name penalties", () => {
  assert.match(cli, /provider\["frequency_penalty"\]/);
  assert.match(cli, /provider\["presence_penalty"\]/);
  assert.match(cli, /frequencyPenalty: \{value\}/);
  assert.match(cli, /presencePenalty: \{value\}/);
  assert.match(shell, /frequency_penalty: configured\.frequency_penalty_label\(\)/);
  assert.match(shell, /presence_penalty: configured\.presence_penalty_label\(\)/);
  assert.match(shell, /provider\.frequency_penalty\.is_none\(\)/);
  assert.match(shell, /provider\.presence_penalty\.is_none\(\)/);
});

test("ui validates and renders penalty labels", () => {
  assert.match(app, /function providerFrequencyPenaltyText/);
  assert.match(app, /function providerPresencePenaltyText/);
  assert.match(app, /providerFrequencyPenaltyText\(p\.frequency_penalty\)/);
  assert.match(app, /providerPresencePenaltyText\(p\.presence_penalty\)/);
  assert.match(app, /providerFrequencyPenaltyText\(current\.frequency_penalty\)/);
  assert.match(app, /providerPresencePenaltyText\(current\.presence_penalty\)/);
  assert.match(app, /frequency_penalty: 0\.4/);
  assert.match(app, /presence_penalty: 0\.3/);
  assert.match(app, /frequencyPenalty 0\.6/);
  assert.match(app, /presencePenalty -0\.2/);
});
