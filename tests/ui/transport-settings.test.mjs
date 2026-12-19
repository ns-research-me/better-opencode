/* Round 324 provider transport (OpenCode parity
 * rows 5/6/7/9): provider settings.transport
 * http applies exactly, websocket is carried
 * with a warning and falls back to HTTP (no
 * WebSocket channel here, never claimed), and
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
const checks = read("scripts/check-ui.mjs");

test("core: transport parses, merges trusted-only, falls back", () => {
  for (const needle of [
    "pub fn usable_transport",
    "pub fn parse_settings_transport",
    "settings_transport_applies_http_websocket_falls_back",
    "fall back to HTTP",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(merged.includes("transport_merges_trusted_only"));
  assert.ok(config.includes("import_and_inspect_transport"));
  assert.ok(config.includes("websocket (falls back to HTTP)"));
});

test("CLI/shell: transport listed, shell DTO carries it", () => {
  assert.ok(cli.includes('provider["transport"]'));
  assert.ok(cli.includes("transport: websocket (falls back to HTTP)"));
  assert.ok(shell.includes("transport: String,"));
  assert.ok(shell.includes("configured.transport_label()"));
});

test("DEMO stages transport labels; Settings validates", () => {
  assert.ok(app.includes('transport: "http"'));
  assert.ok(app.includes("function providerTransportText"));
  assert.ok(app.includes("websocket warns and falls"));
  assert.ok(checks.includes("merged transport named"));
  assert.ok(checks.includes("custom transport named"));
});
