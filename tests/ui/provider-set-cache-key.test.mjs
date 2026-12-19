/* Round 310 provider setCacheKey (OpenCode parity
 * rows 5/6/9): options/settings setCacheKey merges
 * from trusted/user layers, carries through import,
 * and sends a stable prompt_cache_key on chat/stream
 * bodies. Core/CLI behaviour is Rust-tested; here
 * the UI/DEMO/shell wiring is pinned as contract
 * (Tauri shell uncompiled on this VM —
 * webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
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
const checks = read("scripts/check-ui.mjs");

test("core: setCacheKey parses, merges trusted-only, sends stable key", () => {
  for (const needle of [
    "pub fn prompt_cache_key",
    "set_cache_key_sends_stable_prompt_cache_key",
    "with_set_cache_key(preset.set_cache_key == Some(true))",
    "body[\"prompt_cache_key\"]",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(merged.includes("provider_set_cache_key_merges_trusted_only"));
  assert.ok(merged.includes("parse_provider_set_cache_key"));
  /* The round-295 not-applied warning is gone for
   * this key; other package settings still warn. */
  assert.ok(!merged.includes('"setCacheKey" is not applied'));
  assert.ok(config.includes('"set_cache_key",'));
});

test("CLI/shell: setCacheKey listed, custom entry preserved", () => {
  assert.ok(cli.includes('provider["set_cache_key"]'));
  assert.ok(cli.includes("setCacheKey: {}"));
  assert.ok(cli.includes("not sent to Experiential Labs"));
  assert.ok(shell.includes("set_cache_key: Option<bool>"));
  assert.ok(shell.includes("provider.set_cache_key.is_none()"));
});

test("DEMO stages setCacheKey labelled; Settings validates before showing", () => {
  assert.ok(app.includes("set_cache_key: true,"));
  assert.ok(app.includes("function providerSetCacheKeyText"));
  assert.ok(app.includes('value === true'));
  assert.ok(checks.includes("merged provider setCacheKey named"));
  assert.ok(checks.includes("custom provider setCacheKey named"));
});
