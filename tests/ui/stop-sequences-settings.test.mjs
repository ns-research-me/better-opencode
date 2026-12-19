/* Round 337: provider/model
 * `settings.stopSequences` (or v1
 * `options.stopSequences`) applies as
 * the default Chat `stop`, only when
 * the turn set none (model wins over
 * provider; explicit turn/agent/
 * variant/flag/config sampling and
 * body values win; unset
 * byte-identical); trusted layers
 * only, Experiential Labs never;
 * listings name the count only,
 * sequences never shown; DEMO staging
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

test("core parses and applies settings stopSequences", () => {
  assert.match(core, /pub fn parse_settings_stop_sequences/);
  assert.match(core, /fn stop_sequences_for/);
  assert.match(core, /settings_stop_sequences_applies_provider_model/);
  assert.match(core, /stopSequences \{\}/);
});

test("config and merged layers carry stopSequences trusted-only", () => {
  assert.match(config, /stop_sequence_count_label/);
  assert.match(config, /import_and_inspect_stop_sequences/);
  assert.match(merged, /stop_sequences_merges_trusted_only/);
  assert.match(merged, /settings\.stopSequences is not applied/);
});

test("cli and shell name the stop count only", () => {
  assert.match(cli, /provider\["stop_sequence_count"\]/);
  assert.match(cli, /stopSequences: \{\} \(values not shown\)/);
  assert.match(shell, /stop_sequence_count: configured\.stop_sequence_count_label\(\)/);
  assert.match(shell, /provider\.stop_sequences\.is_none\(\)/);
});

test("ui validates and renders stopSequences count labels", () => {
  assert.match(app, /function providerStopSequencesText/);
  assert.match(app, /providerStopSequencesText\(p\.stop_sequence_count\)/);
  assert.match(app, /providerStopSequencesText\(current\.stop_sequence_count\)/);
  assert.match(app, /stop_sequence_count: 3/);
  assert.match(app, /stopSequences 2/);
});

test("stopSequences semantics stated in Settings text", () => {
  assert.match(app, /settings\.stopSequences \(or v1 /);
  assert.match(app, /options\.stopSequences\) default /);
  assert.match(app, /sent as stop when the turn set /);
});
