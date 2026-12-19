/* Round 329: provider/model/variant
 * `settings.serviceTier` (or v1
 * `options.serviceTier`) applies as the
 * Chat wire `service_tier`,
 * most-specific-wins (configured
 * body.service_tier wins; unset
 * byte-identical); trusted layers only so
 * a checkout cannot raise turn billing,
 * no agent option, Experiential Labs
 * never; DEMO staging persists nothing. */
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

test("core parses and applies settings serviceTier", () => {
  assert.match(core, /pub fn usable_service_tier/);
  assert.match(core, /pub fn parse_settings_service_tier/);
  assert.match(core, /fn service_tier_for/);
  assert.match(core, /settings_service_tier_applies_provider_model_variant/);
  assert.match(variants, /variant_service_tier_parses_both_spellings/);
});

test("config and merged layers carry service tier trusted-only", () => {
  assert.match(config, /service_tier_label/);
  assert.match(config, /import_and_inspect_service_tier/);
  assert.match(merged, /service_tier_merges_trusted_only/);
  assert.match(merged, /settings\.serviceTier is not applied/);
});

test("cli and shell name service tier", () => {
  assert.match(cli, /provider\["service_tier"\]/);
  assert.match(cli, /serviceTier: \{tier\}/);
  assert.match(shell, /service_tier: configured\.service_tier_label\(\)/);
  assert.match(shell, /provider\.service_tier\.is_none\(\)/);
});

test("ui validates and renders service tier labels", () => {
  assert.match(app, /function providerServiceTierText/);
  assert.match(app, /providerServiceTierText\(p\.service_tier\)/);
  assert.match(app, /providerServiceTierText\(current\.service_tier\)/);
  assert.match(app, /service_tier: "flex"/);
  assert.match(app, /serviceTier priority/);
  assert.match(app, /serviceTier fast/);
});
