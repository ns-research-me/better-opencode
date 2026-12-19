/* Round 325 provider/model compaction type
 * (OpenCode parity rows 5/6/7/9):
 * settings.compaction.type summary applies
 * exactly (local summary), native is carried
 * with a warning and falls back to the local
 * summary (no provider compaction endpoint
 * here, none contacted, never claimed), a
 * model type wins over the provider type,
 * variant spellings warn, and Experiential
 * Labs never receives it.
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

test("core: compaction parses, merges trusted-only, falls back", () => {
  for (const needle of [
    "pub fn usable_compaction_type",
    "pub fn parse_settings_compaction",
    "pub fn compaction_type_for",
    "settings_compaction_summary_exact_native_falls_back",
    "falls back to the local summary",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(merged.includes("compaction_merges_trusted_only"));
  assert.ok(config.includes("import_and_inspect_compaction_type"));
  assert.ok(config.includes("native (falls back to summary)"));
  assert.ok(variants.includes("variant_compaction_warns_not_applied"));
});

test("CLI/shell: compaction listed, shell DTO carries it", () => {
  assert.ok(cli.includes('provider["compaction_type"]'));
  assert.ok(cli.includes("compaction: {compaction_type}"));
  assert.ok(shell.includes("compaction_type: String,"));
  assert.ok(shell.includes("configured.compaction_type_label()"));
});

test("DEMO stages compaction labels; Settings validates", () => {
  assert.ok(app.includes('compaction_type: "native (falls back to summary)"'));
  assert.ok(app.includes("function providerCompactionText"));
  assert.ok(app.includes("native warns and falls"));
  assert.ok(checks.includes("merged compaction named"));
  assert.ok(checks.includes("custom compaction named"));
});
