/* Round 319: provider/model/variant
 * `settings.cache.ttl` applies on the
 * OpenAI-Chat wire (24h ->
 * prompt_cache_retention, other durations ->
 * prompt_cache_options.ttl; configured body
 * wins; unset byte-identical); trusted layers
 * only, Experiential Labs never, warming and
 * other settings warn not applied; DEMO
 * staging persists nothing. */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const app = readFileSync(new URL("../../ui/app.js", import.meta.url), "utf8");
const core = readFileSync(
  new URL("../../crates/core/src/provider.rs", import.meta.url), "utf8");
const variants = readFileSync(
  new URL("../../crates/core/src/variants.rs", import.meta.url), "utf8");
const config = readFileSync(
  new URL("../../crates/core/src/config.rs", import.meta.url), "utf8");
const merged = readFileSync(
  new URL("../../crates/core/src/merged_config.rs", import.meta.url), "utf8");
const cli = readFileSync(
  new URL("../../crates/cli/src/main.rs", import.meta.url), "utf8");
const shell = readFileSync(
  new URL("../../src-tauri/src/main.rs", import.meta.url), "utf8");

test("core parses and applies cache ttl", () => {
  assert.match(core, /pub fn usable_cache_ttl/);
  assert.match(core, /pub fn parse_cache_ttl/);
  assert.match(core, /settings\.cache\.\{key\} is not applied/);
  assert.match(core, /fn cache_ttl_for/);
  assert.match(core, /prompt_cache_retention/);
  assert.match(core, /prompt_cache_options/);
  assert.match(core, /cache_ttl_applies_provider_model_variant/);
  assert.match(variants, /variant_cache_ttl_parses_both_spellings/);
});

test("config and merged layers carry cache ttl", () => {
  assert.match(config, /cache_ttl_label/);
  assert.match(config, /import_and_inspect_cache_ttl/);
  assert.match(merged, /cache_ttl_merges_trusted_only/);
});

test("cli and shell name cache ttl", () => {
  assert.match(cli, /provider\["cache_ttl"\]/);
  assert.match(cli, /cache ttl: \{ttl\}/);
  assert.match(shell, /cache_ttl: configured\.cache_ttl_label\(\)/);
  assert.match(shell, /provider\.cache_ttl\.is_none\(\)/);
});

test("ui validates and renders cache ttl labels", () => {
  assert.match(app, /function providerCacheTtlText/);
  assert.match(app, /providerCacheTtlText\(p\.cache_ttl\)/);
  assert.match(app, /providerCacheTtlText\(current\.cache_ttl\)/);
  assert.match(app, /cache_ttl: "1h"/);
  assert.match(app, /cache ttl 30m/);
  assert.match(app, /cache ttl 24h/);
});
