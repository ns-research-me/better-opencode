/* Round 335: provider/model
 * `settings.seed` (or v1 `options.seed`)
 * applies as the default Chat `seed`,
 * only when the turn set none (model wins
 * over provider; explicit
 * turn/agent/variant/flag/config sampling
 * and body.seed win; unset
 * byte-identical; seed 0 is real);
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

test("core parses and applies settings seed", () => {
  assert.match(core, /pub fn parse_settings_seed/);
  assert.match(core, /fn seed_for/);
  assert.match(core, /settings_seed_applies_provider_model/);
  assert.match(core, /seed \{value\}/);
});

test("config and merged layers carry seed trusted-only", () => {
  assert.match(config, /seed_label/);
  assert.match(config, /import_and_inspect_seed/);
  assert.match(merged, /seed_merges_trusted_only/);
  assert.match(merged, /settings\.seed is not applied/);
});

test("cli and shell name seed", () => {
  assert.match(cli, /provider\["seed"\]/);
  assert.match(cli, /seed: \{value\}/);
  assert.match(shell, /seed: configured\.seed_label\(\)/);
  assert.match(shell, /provider\.seed\.is_none\(\)/);
});

test("ui validates and renders seed labels", () => {
  assert.match(app, /function providerSeedText/);
  assert.match(app, /providerSeedText\(p\.seed\)/);
  assert.match(app, /providerSeedText\(current\.seed\)/);
  assert.match(app, /seed: 7/);
  assert.match(app, /seed 42/);
});

test("seed semantics stated in Settings text", () => {
  assert.match(app, /settings\.seed \(or v1 options\.seed\)/);
  assert.match(app, /default sent as seed when the turn/);
});
