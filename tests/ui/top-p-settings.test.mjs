/* Round 332: provider/model
 * `settings.topP` (or v1 `options.topP`)
 * applies as the default Chat `top_p`,
 * only when the turn set none (model wins
 * over provider; explicit
 * turn/agent/variant/flag/config sampling
 * and body.top_p win; unset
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

test("core parses and applies settings topP", () => {
  assert.match(core, /pub fn parse_settings_top_p/);
  assert.match(core, /fn top_p_for/);
  assert.match(core, /settings_top_p_applies_provider_model/);
  assert.match(core, /topP \{value\}/);
});

test("config and merged layers carry topP trusted-only", () => {
  assert.match(config, /top_p_label/);
  assert.match(config, /import_and_inspect_top_p/);
  assert.match(merged, /top_p_merges_trusted_only/);
  assert.match(merged, /settings\.topP is not applied/);
});

test("cli and shell name topP", () => {
  assert.match(cli, /provider\["top_p"\]/);
  assert.match(cli, /topP: \{value\}/);
  assert.match(shell, /top_p: configured\.top_p_label\(\)/);
  assert.match(shell, /provider\.top_p\.is_none\(\)/);
});

test("ui validates and renders topP labels", () => {
  assert.match(app, /function providerTopPText/);
  assert.match(app, /providerTopPText\(p\.top_p\)/);
  assert.match(app, /providerTopPText\(current\.top_p\)/);
  assert.match(app, /top_p: 0\.9/);
  assert.match(app, /topP 0\.95/);
});
