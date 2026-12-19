/* Round 331: provider/model
 * `settings.temperature` (or v1
 * `options.temperature`) applies as the
 * default Chat `temperature`, only when the
 * turn set none (model wins over provider;
 * explicit turn/agent/variant/flag/config
 * sampling and body.temperature win; unset
 * byte-identical; capabilities.temperature
 * false withholds it); trusted layers only,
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

test("core parses and applies settings temperature", () => {
  assert.match(core, /pub fn parse_settings_temperature/);
  assert.match(core, /fn temperature_for/);
  assert.match(core, /settings_temperature_applies_provider_model/);
  assert.match(core, /temperature \{value\}/);
});

test("config and merged layers carry temperature trusted-only", () => {
  assert.match(config, /temperature_label/);
  assert.match(config, /import_and_inspect_temperature/);
  assert.match(merged, /temperature_merges_trusted_only/);
  assert.match(merged, /settings\.temperature is not applied/);
});

test("cli and shell name temperature", () => {
  assert.match(cli, /provider\["temperature"\]/);
  assert.match(cli, /temperature: \{value\}/);
  assert.match(shell, /temperature: configured\.temperature_label\(\)/);
  assert.match(shell, /provider\.temperature\.is_none\(\)/);
});

test("ui validates and renders temperature labels", () => {
  assert.match(app, /function providerTemperatureText/);
  assert.match(app, /providerTemperatureText\(p\.temperature\)/);
  assert.match(app, /providerTemperatureText\(current\.temperature\)/);
  assert.match(app, /temperature: 0\.7/);
  assert.match(app, /temperature 0\.2/);
});
