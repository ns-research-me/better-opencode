/* Round 336: provider/model
 * `settings.maxTokens` (or v1
 * `options.maxTokens`) applies as the
 * default Chat `max_tokens`, only when
 * the turn set none under either
 * spelling (model wins over provider;
 * explicit turn/agent/variant/flag/
 * config sampling and body values win;
 * a declared output limit still caps
 * it; unset byte-identical); trusted
 * layers only, Experiential Labs
 * never; DEMO staging persists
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

test("core parses and applies settings maxTokens", () => {
  assert.match(core, /pub fn parse_settings_max_tokens/);
  assert.match(core, /fn max_tokens_for/);
  assert.match(core, /settings_max_tokens_applies_provider_model/);
  assert.match(core, /maxTokens \{value\}/);
});

test("config and merged layers carry maxTokens trusted-only", () => {
  assert.match(config, /max_tokens_label/);
  assert.match(config, /import_and_inspect_max_tokens/);
  assert.match(merged, /max_tokens_merges_trusted_only/);
  assert.match(merged, /settings\.maxTokens is not applied/);
});

test("cli and shell name maxTokens", () => {
  assert.match(cli, /provider\["max_tokens"\]/);
  assert.match(cli, /maxTokens: \{value\}/);
  assert.match(shell, /max_tokens: configured\.max_tokens_label\(\)/);
  assert.match(shell, /provider\.max_tokens\.is_none\(\)/);
});

test("ui validates and renders maxTokens labels", () => {
  assert.match(app, /function providerMaxTokensText/);
  assert.match(app, /providerMaxTokensText\(p\.max_tokens\)/);
  assert.match(app, /providerMaxTokensText\(current\.max_tokens\)/);
  assert.match(app, /max_tokens: 8192/);
  assert.match(app, /maxTokens 4096/);
});

test("maxTokens semantics stated in Settings text", () => {
  assert.match(app, /settings\.maxTokens \(or v1 /);
  assert.match(app, /options\.maxTokens\) default sent /);
  assert.match(app, /as max_tokens when the turn set /);
});
