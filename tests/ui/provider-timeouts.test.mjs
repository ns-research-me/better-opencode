/* Round 309 provider timeouts (OpenCode parity
 * rows 5/6/9): options/settings timeout,
 * headerTimeout and chunkTimeout (ms or false)
 * merge from trusted/user layers, carry through
 * import, and bound send/headers/chunks in the
 * client. Core/CLI behaviour is Rust-tested; here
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

test("core: timeouts parse, merge trusted-only, enforce by name", () => {
  for (const needle of [
    "pub struct ProviderTimeouts",
    "parse_provider_timeout",
    "provider_timeouts_enforced_by_name",
    "headerTimeout",
    "chunkTimeout",
    "with_timeouts(preset.timeouts)",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(merged.includes("provider_timeouts_merge_trusted_only"));
  assert.ok(merged.includes("parse_provider_timeouts"));
  /* The round-295 not-applied warning is gone. */
  assert.ok(!merged.includes("settings.timeout is not applied"));
  assert.ok(config.includes('"timeouts",'));
});

test("CLI/shell: timeouts listed, custom entry preserved", () => {
  assert.ok(cli.includes('provider["timeouts"]'));
  assert.ok(cli.includes("timeouts: {}"));
  assert.ok(shell.includes(
    "timeouts: boc_core::provider::ProviderTimeouts"));
  assert.ok(shell.includes("provider.timeouts.is_empty()"));
});

test("DEMO stages timeouts labelled; Settings validates before showing", () => {
  assert.ok(app.includes(
    "timeouts: { timeout: 600000, headerTimeout: false,"));
  assert.ok(app.includes("function providerTimeoutsText"));
  assert.ok(app.includes("value <= 86400000"));
  assert.ok(checks.includes("merged provider timeouts named"));
  assert.ok(checks.includes("custom provider timeouts named"));
});
