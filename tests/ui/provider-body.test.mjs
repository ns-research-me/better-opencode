/* Round 311 provider body (OpenCode parity rows
 * 5/6/8/9): provider `body` JSON fields merge from
 * trusted/user layers into chat/stream requests
 * under the turn's own fields, reserved keys
 * refused, values never shown. Core/CLI behaviour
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
const config = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

test("core: body parses, merges trusted-only, reserved refused", () => {
  for (const needle of [
    "pub fn sanitize_provider_body",
    "provider_body_merges_under_turn_and_refuses_reserved",
    ".with_body(&preset.body)",
    "RESERVED_BODY_KEYS",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(merged.includes("provider_body_merges_trusted_only"));
  assert.ok(!merged.includes('["body", "canonical"'));
  assert.ok(config.includes('"body",'));
});

test("CLI/shell: body field names listed, entry preserved", () => {
  assert.ok(cli.includes('provider["body_keys"]'));
  assert.ok(cli.includes("body: {} (values not shown)"));
  assert.ok(cli.includes('"body_keys": boc_core::provider::sanitize_provider_body'));
  assert.ok(shell.includes("body_keys: Vec<String>"));
  assert.ok(shell.includes("provider.body.is_empty()"));
});

test("DEMO stages body names labelled; Settings validates", () => {
  assert.ok(app.includes('body_keys: ["metadata", "provider"],'));
  assert.ok(app.includes("function providerBodyText"));
  assert.ok(checks.includes("merged provider body named"));
  assert.ok(checks.includes("custom provider body named"));
});
