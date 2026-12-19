/* Round 299 provider `env` fallback chain
 * (OpenCode parity rows 5/6/7): the ordered
 * credential-variable names from a native V2
 * `env` array are carried whole through live
 * merge and import, resolved at use time with
 * first set non-empty winning. Core/CLI behaviour
 * is Rust-tested; here the UI/DEMO/shell wiring
 * is pinned as contract (Tauri shell uncompiled
 * on this VM — webkit2gtk/gtk).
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
const checks = read("scripts/check-ui.mjs");

test("core: chain carried whole, resolved first-set at use time", () => {
  for (const needle of [
    "api_key_env_fallbacks",
    "api_key_env_chain",
    "resolve_api_key_with_env",
    "api_key_env_fallback_chain_first_set_wins",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(merged.includes(
    "provider.api_key_env_fallbacks = names.collect()"));
  /* The round-295 parse-time pick + not-applied
   * warning are gone. */
  assert.ok(!merged.includes("not applied as fallbacks"));
  assert.ok(!merged.includes("only the first set one is applied"));
});

test("CLI/shell: chain listed names-only, label names supplier", () => {
  assert.ok(cli.includes('"api_key_env_fallbacks"'));
  assert.ok(cli.includes("first set wins"));
  assert.ok(cli.includes("env_fallback_chain_selects_and_lists_names_only"));
  assert.ok(shell.includes("api_key_env_fallbacks: Vec<String>"));
  assert.ok(shell.includes("preset.api_key_env_chain()"));
});

test("DEMO stages chain labelled; Settings shows names only", () => {
  assert.ok(app.includes(
    'api_key_env_chain: ["ACME_API_KEY", "ACME_FALLBACK_KEY"]'));
  assert.ok(app.includes(
    'api_key_env_fallbacks: ["ACME_FALLBACK_KEY"]'));
  assert.ok(app.includes("function validEnvChain"));
  assert.ok(app.includes("function envChainText"));
  assert.ok(checks.includes("merged env fallback chain named"));
  assert.ok(checks.includes("custom env fallback chain named"));
});
