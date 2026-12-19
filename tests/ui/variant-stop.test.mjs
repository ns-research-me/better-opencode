/* Round 304 variant stop persistence (OpenCode
 * parity rows 5/9): a config-declared variant's
 * `stop` sequences survive import + config
 * re-save in config.json, while every listing
 * stays names-only. Core behaviour is
 * Rust-tested; here the persistence surface and
 * DEMO staging are pinned as contract (Tauri
 * shell uncompiled on this VM — webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const variants = read("crates/core/src/variants.rs");
const agents = read("crates/core/src/agents.rs");
const config = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

test("core: variant persistence writes stop, listings omit it", () => {
  for (const needle of [
    "impl Serialize for ModelVariant",
    '"stop_sequences".to_string()',
    "variant_stop_persists_but_options_listing_omits_it",
    "variant_stop_survives_import_save_and_resave",
    "invalid_persisted_variant_stop_is_named_not_echoed",
  ]) {
    assert.ok(variants.includes(needle) || config.includes(needle), needle);
  }
  // Agent options keep the listing-safe omission.
  assert.ok(agents.includes("#[serde(skip_serializing)]\n    pub stop_sequences"));
  assert.ok(agents.includes("validated_stop_sequences"));
});

test("DEMO stages variant stop persistence, labelled, persists nothing", () => {
  assert.ok(app.includes(
    "declared variant stop sequences persist in config.json on re-save; listings show names only (DEMO)"));
  assert.ok(checks.includes("variant stop persistence stated"));
});
