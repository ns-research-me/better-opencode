/* Round 315 model metadata (OpenCode parity rows
 * 5/6/7/9): models.<id>.name/limit/cost/
 * capabilities — display name, context/input/
 * output limits, per-million pricing incl. cache,
 * tools/temperature/modalities. Trusted/user
 * layers only, never for Experiential Labs.
 * Core/CLI behaviour is Rust-tested; here
 * UI/DEMO/shell wiring is pinned (Tauri shell
 * uncompiled). Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const cli = read("crates/cli/src/main.rs");
const shell = read("src-tauri/src/main.rs");
const merged = read("crates/core/src/merged_config.rs");
const provider = read("crates/core/src/provider.rs");
const config = read("crates/core/src/config.rs");
const usage = read("crates/core/src/usage.rs");
const checks = read("scripts/check-ui.mjs");

test("core: metadata parses, merges, applies, guards", () => {
  for (const needle of [
    "pub struct ModelMetadata",
    "pub fn parse_model_metadata",
    "model_metadata_parses_applies_and_guards",
    ".with_model_metadata(&preset.model_metadata)",
    "pub fn check_model_capabilities",
    "effective_context",
  ]) {
    assert.ok(provider.includes(needle) || read("crates/core/src/types.rs").includes(needle), needle);
  }
  assert.ok(merged.includes("model_metadata_merges_trusted_only"));
  assert.ok(config.includes('"model_metadata"'));
  assert.ok(config.includes("import_and_inspect_model_metadata"));
  assert.ok(usage.includes("cache_pricing_prices_the_reported_split"));
});

test("CLI/shell: labels listed, compaction uses effective window", () => {
  assert.ok(cli.includes('provider["model_metadata"]'));
  assert.ok(cli.includes("model metadata: {}"));
  assert.ok(cli.includes("p.model_metadata_labels()"));
  assert.ok(cli.includes("m.effective_context()"));
  assert.ok(shell.includes("model_metadata: Vec<String>"));
  assert.ok(shell.includes("provider.model_metadata.is_empty()"));
  assert.ok(shell.includes("m.effective_context()"));
});

test("DEMO stages metadata labels; Settings validates", () => {
  assert.ok(app.includes("model_metadata: [\"acme-1 (Acme One); family acme; type chat; releaseDate 2026-01-15; context 200000"));
  assert.ok(app.includes("model_metadata: [\"my-model-7b (My Model 7B); family my-model; type chat; releaseDate 2026-01; context 128000"));
  assert.ok(app.includes("function providerModelMetadataText"));
  assert.ok(checks.includes("merged model metadata named"));
  assert.ok(checks.includes("custom model metadata named"));
  assert.ok(checks.includes("model metadata semantics stated"));
});
