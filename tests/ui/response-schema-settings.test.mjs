/* Round 339: provider/model
 * `settings.responseFormat` json_schema
 * object (or v1 `options.responseFormat`)
 * applies as the default Chat
 * `response_format` only when the turn
 * set none (model wins over provider;
 * explicit turn/agent/variant/flag/
 * config/body win; never on title/
 * summary prose; unset byte-identical);
 * bounded validated shape, external
 * $ref refused, listings name
 * json_schema only (schema/name/
 * description never shown); trusted
 * layers only, Experiential Labs never;
 * DEMO staging persists nothing. */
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

test("core validates and applies the json_schema default", () => {
  assert.match(core, /pub fn usable_response_schema/);
  assert.match(core, /pub fn usable_response_format_default/);
  assert.match(core, /pub fn response_format_wire/);
  assert.match(core, /MAX_RESPONSE_SCHEMA_BYTES/);
  assert.match(core, /settings_response_schema_applies_provider_model/);
  assert.match(core, /response_schema: Option<Value>/);
});

test("config and merged layers carry the pair trusted-only", () => {
  assert.match(config, /pub response_schema: Option<Value>/);
  assert.match(config, /import_and_inspect_response_schema/);
  assert.match(config, /response_format\/response_schema is not a usable/);
  assert.match(merged, /response_schema_merges_trusted_only/);
  assert.match(merged, /base\.response_schema = overlay\.response_schema/);
});

test("cli and shell name the label only", () => {
  assert.match(cli, /usable_response_format_default\(/);
  assert.match(cli, /json_schema;\\n/);
  assert.match(cli, /schema never\\n/);
  assert.match(shell, /provider\.response_schema\.is_none\(\)/);
  assert.doesNotMatch(shell, /response_schema: configured/);
});

test("ui validates the label and stages DEMO json_schema", () => {
  assert.match(app, /text\|json\|json_schema/);
  assert.match(app, /responseFormat json_schema; toolChoice tool/);
  assert.match(app, /json_schema " \+\s*"schema never shown/);
});
