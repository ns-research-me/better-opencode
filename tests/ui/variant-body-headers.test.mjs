/* Round 313 per-variant body/headers (OpenCode
 * parity rows 5/6/8/9): variants[].body/headers
 * apply after provider and model values only
 * when that variant is selected for the
 * turn/child, nested body deep-merges, reserved
 * refused, values never shown. Core/CLI
 * behaviour is Rust-tested; here UI/DEMO/shell
 * wiring is pinned (Tauri shell uncompiled).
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
const variants = read("crates/core/src/variants.rs");
const agent = read("crates/core/src/agent.rs");
const subagent = read("crates/core/src/subagent.rs");
const checks = read("scripts/check-ui.mjs");

test("core: variant overrides parse, merge, thread identity", () => {
  for (const needle of [
    "pub fn variant_request_labels",
    "variant_body_headers_apply_after_model",
    ".with_variant_request(&preset.variant_request)",
    "request.variant.as_deref()",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(variants.includes("parse_variant_body"));
  assert.ok(variants.includes("parse_variant_headers"));
  assert.ok(merged.includes("variant_body_headers_merge_trusted_only"));
  assert.ok(agent.includes("with_sampling_params_and_variant"));
  assert.ok(subagent.includes("plan.variant != child_provider.variant_name()"));
});

test("CLI/shell: selected variant threads, labels listed", () => {
  assert.ok(cli.includes(".with_variant(selected_variant.clone())"));
  assert.ok(cli.includes('provider["variant_request"]'));
  assert.ok(cli.includes("variant body/headers: {} (values not shown)"));
  assert.ok(shell.includes(".with_variant(selected_variant.clone())"));
  assert.ok(shell.includes("variant_request: Vec<String>"));
});

test("DEMO stages per-variant labels; Settings validates", () => {
  assert.ok(app.includes(
    'variant_request: ["acme-1#deep body metadata; headers X-Team; cache ttl 24h; encoding none; serviceTier fast"]'));
  assert.ok(app.includes("function providerVariantRequestText"));
  assert.ok(app.includes("function providerVariantLabelsText"));
  assert.ok(checks.includes("merged variant body/headers named"));
  assert.ok(checks.includes("custom variant body/headers named"));
});
