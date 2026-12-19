/* Round 314 modelID alias (OpenCode parity rows
 * 5/6/7/9): models.<id>.modelID — the map key
 * stays selectable, the value is sent as the wire
 * model exactly once, never chained, never for
 * Experiential Labs, trusted/user layers only.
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
const merged = read("crates/core/src/merged_config.rs");
const provider = read("crates/core/src/provider.rs");
const config = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

test("core: alias parses, merges, sends once exact", () => {
  for (const needle of [
    "pub fn usable_model_id",
    "pub fn model_wire_labels",
    "model_wire_id_applies_once_exact_and_never_experiential",
    ".with_model_wire_ids(&preset.model_wire_ids)",
    "pub fn wire_model_for",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(merged.includes("model_wire_id_merges_trusted_only"));
  assert.ok(config.includes('"model_wire_ids"'));
  assert.ok(config.includes("pub fn model_wire_labels"));
});

test("CLI/shell: labels listed, dry-run names wire model", () => {
  assert.ok(cli.includes('provider["model_wire_ids"]'));
  assert.ok(cli.includes("model ids: {} (alias sent as wire id)"));
  assert.ok(cli.includes('"wire_model"'));
  assert.ok(cli.includes("wire model: {wire} (modelID alias)"));
  assert.ok(cli.includes("models.<id>.modelID alias"));
  assert.ok(shell.includes("model_wire_ids: Vec<String>"));
  assert.ok(shell.includes("provider.model_wire_ids.is_empty()"));
  assert.ok(shell.includes("live discovery must not"));
});

test("DEMO stages alias labels; Settings validates", () => {
  assert.ok(app.includes('model_wire_ids: ["acme-1 -> wire-acme-1"]'));
  assert.ok(app.includes('model_wire_ids: ["my-model-7b -> wire-model-7b"]'));
  assert.ok(app.includes("function providerModelWireText"));
  assert.ok(checks.includes("merged model ids named"));
  assert.ok(checks.includes("custom model ids named"));
  assert.ok(checks.includes("modelID semantics stated"));
});
