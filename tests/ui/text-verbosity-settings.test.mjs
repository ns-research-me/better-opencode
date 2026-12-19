/* Round 321: provider/model
 * `settings.textVerbosity` (or v1
 * `options.textVerbosity`) applies as the
 * default wire `verbosity` (model beats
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

test("core parses and applies settings textVerbosity", () => {
  assert.match(core, /pub fn usable_text_verbosity/);
  assert.match(core, /pub fn parse_settings_text_verbosity/);
  assert.match(core, /fn text_verbosity_for/);
  assert.match(core, /settings_text_verbosity_applies_provider_model/);
});

test("config and merged layers carry text verbosity", () => {
  assert.match(config, /text_verbosity_label/);
  assert.match(config, /import_and_inspect_text_verbosity/);
  assert.match(merged, /text_verbosity_merges_trusted_only/);
  assert.match(merged, /settings\.textVerbosity is not applied/);
});

test("cli and shell name text verbosity", () => {
  assert.match(cli, /provider\["text_verbosity"\]/);
  assert.match(cli, /textVerbosity: \{verbosity\}/);
  assert.match(shell, /text_verbosity: configured\.text_verbosity_label\(\)/);
  assert.match(shell, /provider\.text_verbosity\.is_none\(\)/);
});

test("ui validates and renders text verbosity labels", () => {
  assert.match(app, /function providerTextVerbosityText/);
  assert.match(app, /providerTextVerbosityText\(p\.text_verbosity\)/);
  assert.match(app, /providerTextVerbosityText\(current\.text_verbosity\)/);
  assert.match(app, /text_verbosity: "high"/);
  assert.match(app, /textVerbosity low/);
});
