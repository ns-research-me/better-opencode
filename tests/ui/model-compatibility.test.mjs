/* Round 317/318: provider/model
 * `compatibility` OpenAI-Chat fields
 * (reasoningField, requireReasoning,
 * maxTokensField, requireFinishReason,
 * requireAssistantAfterTool,
 * supportsPromptCacheKey, streamUsage,
 * cacheFormat) apply from trusted layers
 * (model overrides provider field-for-field);
 * other-API compatibility fields warn as not
 * applied; Experiential Labs never; DEMO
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

test("core parses and applies compatibility fields", () => {
  assert.match(core, /pub struct ProviderCompatibility/);
  assert.match(core, /fn parse_compatibility/);
  assert.match(core, /compatibility\.\{key\} is not applied/);
  assert.match(core, /fn compatibility_for/);
  assert.match(core, /EXPERIENTIAL_LABS_PRESET_ID/);
  assert.match(core, /reasoning_from/);
  assert.match(core, /with_reasoning_field/);
  assert.match(core, /compatibility_reasoning_and_max_tokens_fields_apply/);
  assert.match(core, /compatibility_cache_and_shape_fields_apply/);
  assert.match(core, /mark_cache_breakpoint/);
  assert.match(core, /with_require_finish_reason/);
});

test("config and merged layers carry compatibility", () => {
  assert.match(config, /compatibility_label/);
  assert.match(config, /import_and_inspect_compatibility/);
  assert.match(merged, /compatibility_merges_trusted_only/);
  assert.match(merged, /compatibility\.overlay\(&overlay\.compatibility\)/);
});

test("cli and shell name compatibility labels", () => {
  assert.match(cli, /provider\["compatibility"\]/);
  assert.match(cli, /compatibility: \{\}/);
  assert.match(cli, /reasoningField read \+/);
  assert.match(shell, /compatibility: configured\.compatibility_label\(\)/);
  assert.match(shell, /provider\.compatibility\.is_empty\(\)/);
});

test("ui validates and renders compatibility labels", () => {
  assert.match(app, /function providerCompatibilityText/);
  assert.match(app, /providerCompatibilityText\(p\.compatibility\)/);
  assert.match(app, /providerCompatibilityText\(current\.compatibility\)/);
  assert.match(app, /compatibility: \"reasoningField provider_thinking, requireReasoning true, maxTokensField max_completion_tokens, cacheFormat anthropic/);
  assert.match(app, /compatibility reasoningField thinking_text/);
});
