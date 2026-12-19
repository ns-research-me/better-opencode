/* Round 326 cache warming (OpenCode parity
 * rows 5/6/7/9): top-level warming and
 * provider/model settings.cache.warming —
 * false applies exactly, enabled is carried
 * with a warning and not applied (billed
 * warming requests are parked, none is
 * sent), model wins over provider over
 * top-level, project config may only
 * disable, the prompt is never stored or
 * echoed, variant spellings warn, and
 * Experiential Labs never receives it.
 * Core/CLI behaviour is Rust-tested; here
 * UI/DEMO/shell wiring is pinned (Tauri shell
 * uncompiled on this VM).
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
const variants = read("crates/core/src/variants.rs");
const checks = read("scripts/check-ui.mjs");

test("core: warming parses, merges trusted-only, parked", () => {
  for (const needle of [
    "pub struct CacheWarming",
    "pub fn parse_warming_value",
    "pub fn parse_cache_settings",
    "pub fn cache_warming_for",
    "cache_warming_disabled_exact_enabled_parked",
    "billed and parked",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(merged.includes("warming_merges_trusted_project_only_disables"));
  assert.ok(config.includes("import_and_inspect_cache_warming"));
  assert.ok(variants.includes("variant_warming_warns_not_applied"));
});

test("CLI/shell: warming listed, shell DTO carries it", () => {
  assert.ok(cli.includes('provider["cache_warming"]'));
  assert.ok(cli.includes("cache warming: {}"));
  assert.ok(cli.includes('value["warming"]'));
  assert.ok(shell.includes("cache_warming: String,"));
  assert.ok(shell.includes("configured.cache_warming_label()"));
});

test("DEMO stages warming labels; Settings validates", () => {
  assert.ok(app.includes("function providerCacheWarmingText"));
  assert.ok(app.includes("function mergedWarmingText"));
  assert.ok(app.includes("billed warming requests parked"));
  assert.ok(checks.includes("merged warming named"));
  assert.ok(checks.includes("custom warming named"));
  assert.ok(checks.includes("top-level warming named"));
});
