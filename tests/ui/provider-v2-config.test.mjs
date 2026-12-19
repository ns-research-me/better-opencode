/* Round 295 native V2 provider entry (OpenCode
 * parity rows 5/6/7/8 improve): `package` +
 * `settings.baseURL/apiKey` + `env` credential names
 * + per-model `disabled` merge live from trusted
 * layers and import; project providers stay ignored.
 * Core behaviour is Rust-tested; here the wiring and
 * DEMO honesty are pinned as contract (Tauri shell
 * uncompiled on this VM — webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const core = read("crates/core/src/merged_config.rs");
const config = read("crates/core/src/config.rs");
const provider = read("crates/core/src/provider.rs");
const checks = read("scripts/check-ui.mjs");

test("core: native V2 provider entry merges live, project ignored", () => {
  for (const needle of [
    "native_v2_provider_entry_merges_live",
    "settings.baseURL",
    "package dialect is not applied",
    "env names",
    "disabled_models",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
});

test("core: import carries V2 provider fields, disabled models known", () => {
  for (const needle of [
    "native_v2_provider_entry_imports",
    "disabled_models",
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(provider.includes("disabled_models_leave_builtin_and_config_lists"));
});

test("UI: DEMO merged row names disabled models, V2 shape stated", () => {
  for (const needle of [
    'disabled_models: ["acme-old"]',
    "disabled models ",
    "native V2 provider entries (package, ",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("merged disabled models named"));
  assert.ok(checks.includes("merged V2 provider shape stated"));
});
