/* Round 316 context-tiered pricing (OpenCode
 * parity rows 5/6/7/9/40): cost.tiers context
 * bands + v1 cost.context_over_200k price the
 * whole request above their threshold;
 * cost.multipliers stays not applied.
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
const provider = read("crates/core/src/provider.rs");
const usage = read("crates/core/src/usage.rs");
const catalog = read("crates/core/src/catalog.rs");
const config = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

test("core: bands parse, price, catalog-display", () => {
  for (const needle of [
    "model_cost_tiers_parse_label_and_apply",
    "context_over_200k",
    "cost.multipliers is not applied",
    "MAX_MODEL_COST_TIERS",
  ]) assert.ok(provider.includes(needle), needle);
  assert.ok(usage.includes(
    "context_tier_pricing_prices_whole_request_above_threshold"));
  assert.ok(catalog.includes("parse_cost_tiers"));
  assert.ok(config.includes('"cost_tiers"'));
});

test("CLI/shell: tiers listed, help states bands", () => {
  assert.ok(cli.includes('entry.insert("cost_tiers"'));
  assert.ok(cli.includes("context_over_200k"));
  assert.ok(cli.includes("multipliers"));
  assert.ok(shell.includes("cost_tiers: Vec::new()"));
});

test("DEMO stages band label + catalog band", () => {
  assert.ok(app.includes("over 180000 in $4/M, out $20/M"));
  assert.ok(app.includes("cost_tiers: [{ context_over_tokens: 100000"));
  assert.ok(app.includes("function catalogPriceText"));
  assert.ok(checks.includes("cost tier semantics stated"));
  assert.ok(checks.includes("models catalog tier band stated"));
});
