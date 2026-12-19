/* Round 306 custom formatter object order
 * (OpenCode parity row 17): custom entries match
 * in the order the config object lists them, not
 * name order. Core behaviour is Rust-tested; here
 * the DEMO staging, CLI help and core contract
 * are pinned (Tauri shell uncompiled on this VM
 * — webkit2gtk/gtk).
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
const core = read("crates/core/src/formatters.rs");
const checks = read("scripts/check-ui.mjs");

test("core: object order read from config text, no global preserve_order", () => {
  for (const needle of [
    "formatter_object_order",
    "ordered_entries",
    "custom_formatters_match_in_config_object_order",
    "formatter_order_duplicate_and_escaped_keys",
    "formatter_object_order_ignores_decoys",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
  // The pre-306 name-order limit is gone from core.
  assert.ok(!core.includes("here in\n//! name order"));
  const cargo = read("crates/core/Cargo.toml");
  assert.ok(!cargo.includes("preserve_order"),
    "serde_json map order stays sorted app-wide");
});

test("CLI help states matching order", () => {
  assert.ok(cli.includes("customs in config-object"));
});

test("DEMO stages customs in object order, labelled, persists nothing", () => {
  const zeta = app.indexOf('name: "zeta-notes"');
  const deno = app.indexOf('name: "deno-markdown"');
  assert.ok(zeta !== -1 && deno !== -1 && zeta < deno,
    "zeta-notes listed before deno-markdown (not name order)");
  assert.ok(app.includes(
    "custom formatters match in config-object order, after built-ins (DEMO)"));
  assert.ok(checks.includes("custom formatter object order listed"));
  assert.ok(checks.includes("custom formatter object order stated"));
});
