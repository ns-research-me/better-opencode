/* Round 312 per-model body/headers (OpenCode
 * parity rows 5/6/8/9): models.<id>.body/headers
 * apply after provider values on chat/stream,
 * nested body deep-merges, reserved refused,
 * values never shown; per-variant passthrough
 * stays refused. Core/CLI behaviour is
 * Rust-tested; here UI/DEMO/shell wiring is
 * pinned (Tauri shell uncompiled on this VM).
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

test("core: per-model overrides merge trusted-only, reserved refused", () => {
  for (const needle of [
    "pub struct ModelRequestConfig",
    "pub fn model_request_labels",
    "pub fn merge_body_fields",
    "model_body_headers_apply_after_provider",
    ".with_model_request(&preset.model_request)",
    "Some(&request.model)",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(merged.includes("model_body_headers_merge_trusted_only"));
  assert.ok(config.includes('"model_request",'));
});

test("CLI/shell: per-model labels listed, entry preserved", () => {
  assert.ok(cli.includes('provider["model_request"]'));
  assert.ok(cli.includes("model body/headers: {} (values not shown)"));
  assert.ok(cli.includes('"model_request":'));
  assert.ok(shell.includes("model_request: Vec<String>"));
  assert.ok(shell.includes("provider.model_request.is_empty()"));
});

test("DEMO stages per-model labels; Settings validates", () => {
  assert.ok(app.includes(
    'model_request: ["acme-1 body metadata; headers X-Team"],'));
  assert.ok(app.includes("function providerModelRequestText"));
  assert.ok(checks.includes("merged model body/headers named"));
  assert.ok(checks.includes("custom model body/headers named"));
});
