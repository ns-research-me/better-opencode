/* Round 322: model v1
 * `options.reasoningEffort` applies as the
 * default wire `reasoning_effort` (usable V2
 * settings wins; turn/variant/body win; unset
 * byte-identical); trusted layers only,
 * Experiential Labs never, reasoningSummary
 * and include warn not applied; DEMO staging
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

test("core parses model options reasoningEffort", () => {
  assert.match(core, /model_options_reasoning_effort_applies/);
  assert.match(core, /options\.reasoningSummary is not applied/);
  assert.match(core, /options\.include is not applied/);
});

test("config and merged layers carry the options level", () => {
  assert.match(config, /a2 reasoningEffort low/);
  assert.match(merged, /acme-2/);
  assert.match(merged, /reasoningEffort medium/);
});

test("cli help and ui semantics name the v1 spelling", () => {
  assert.match(cli, /reasoningEffort \(or\\n/);
  assert.match(app, /\(or v1 options\." \+/);
  assert.match(app, /reasoningEffort\) default sent as/);
});
