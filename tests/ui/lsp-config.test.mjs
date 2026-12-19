/* Round 279/281/282/283 OpenCode `lsp` config (parity
 * rows 5/6/16): false/per-server disabled
 * switches servers off, trusted command/env/
 * initialization/extensions override the
 * built-in launch or define a custom server,
 * project config tighten-only (disable by name),
 * omitted does not disable the on-demand gated
 * tool. Core parse/merge/tool behaviour
 * is Rust-tested; here the DEMO Settings surface
 * and CLI/shell wiring are pinned (Tauri shell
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const lsp = read("crates/core/src/lsp.rs");
const merged = read("crates/core/src/merged_config.rs");
const checks = read("scripts/check-ui.mjs");

test("DEMO merged row states lsp config, labelled", () => {
  assert.match(app, /lsp: \{ enabled: true, enabled_source: "user"/);
  assert.match(app, /function mergedLspText/);
  assert.match(app, /mergedLspText\(merged\)/);
  assert.match(checks, /lsp typescript disabled stated/);
});

test("project config may only disable, stated in UI", () => {
  assert.match(app, /project config may only disable, never enable or define a command/);
  assert.match(lsp, /project config may only/);
  assert.match(merged, /parse_lsp_layer\(&root, &source, false/);
});

test("omitted lsp does not disable the gated tool, stated", () => {
  assert.match(app, /omitting lsp does not disable/);
  assert.match(lsp, /omitting `lsp` does \*\*not\*\* disable/);
});

test("CLI and shell install merged lsp on the registry", () => {
  assert.match(cli, /\.with_lsp\(merged\.lsp\.clone\(\)\)/);
  assert.match(shell, /registry\.with_lsp\(merged\.lsp\.clone\(\)\)/);
  assert.match(cli, /with_settings\(merged\.lsp\.clone\(\)\)/);
});

test("summaries carry presence/names only, never values", () => {
  assert.match(lsp, /env_names: server\.env\.keys\(\)/);
  assert.match(lsp, /has_command: server\.command\.is_some\(\)/);
  assert.match(app, /env_names: \["RUST_LOG"\]/);
});

test("round 281 DEMO custom server stated with extensions", () => {
  assert.match(app, /id: "pyright"/);
  assert.match(app, /extensions: \["py"\]/);
  assert.match(app, /id: "pyright"[\s\S]*?custom: false, usable: true/);
  assert.match(checks, /lsp custom extensions stated/);
});

test("round 281 merged row renders extensions/incomplete", () => {
  assert.match(app, /server\.extensions\.map/);
  assert.match(app, /incomplete custom server \(needs command \+/);
  assert.match(lsp, /incomplete custom server \(needs command \+ extensions/);
});

test("round 281 core defines custom servers from trusted config", () => {
  assert.match(lsp, /pub struct LspServerDef/);
  assert.match(lsp, /fn parse_lsp_extensions/);
  assert.match(lsp, /custom_usable/);
  assert.match(merged, /define custom servers/);
});

test("round 281 CLI --language takes a custom server id", () => {
  assert.match(cli, /--language <server-id>/);
  assert.match(cli, /normalize_server_id\(value\)/);
  assert.match(cli, /custom server, extensions/);
});

test("round 281 summaries carry extensions/custom, never command", () => {
  assert.match(lsp, /pub extensions: Vec<String>/);
  assert.match(lsp, /custom: builtin_server_id\(id\)\.is_none\(\)/);
  assert.match(cli, /"custom": true/);
});

test("round 282 core runs implementation + call hierarchy two-step", () => {
  assert.match(lsp, /"textDocument\/implementation"/);
  assert.match(lsp, /"textDocument\/prepareCallHierarchy"/);
  assert.match(lsp, /"callHierarchy\/incomingCalls"/);
  assert.match(lsp, /"callHierarchy\/outgoingCalls"/);
  assert.match(lsp, /"implementation": \{"linkSupport": true\}/);
  assert.match(lsp, /"callHierarchy": \{\}/);
  /* The prepared item (opaque data included) goes
   * back to the same server; no position is sent
   * for incoming/outgoing. */
  assert.match(lsp, /json!\({"item": item}\)/);
  assert.match(lsp, /no usable call hierarchy item/);
});

test("round 282 CLI query takes the new operations, position required", () => {
  assert.match(cli, /goToImplementation\|prepareCallHierarchy\|incomingCalls\|outgoingCalls/);
  assert.match(cli, /operation\.needs_position\(\)/);
  assert.match(cli, /prepare\\n.*the hierarchy item internally/s);
});

test("round 282 DEMO incomingCalls card, labelled, checks pinned", () => {
  assert.match(app, /operation: "incomingCalls"/);
  assert.match(app, /call at src\/main\.rs:2:18 \(DEMO\)/);
  assert.match(checks, /lsp incomingCalls card present/);
  assert.match(checks, /lsp call site shown/);
});

test("round 283 catalog definitions, installed-only, no download", () => {
  assert.match(lsp, /pub const BUILTIN_DEFS/);
  assert.match(lsp, /32 of OpenCode's 34/);
  assert.match(lsp, /never downloaded/);
  assert.match(lsp, /unavailable_servers/);
  assert.match(cli, /not installed \(skipped in scans, never downloaded/);
});

test("round 283 DEMO catalog gopls project-disabled, labelled", () => {
  assert.match(app, /id: "gopls", disabled: true/);
  assert.match(checks, /lsp catalog gopls disabled stated/);
});

test("round 283 doctor groups uninstalled catalog servers", () => {
  const doctor = read("crates/core/src/doctor.rs");
  assert.match(doctor, /lsp-catalog/);
  assert.match(doctor, /built-in catalog servers not installed/);
});

test("round 308 csharp/fsharp/julials/oxlint catalog, eslint/razor custom-only", () => {
  assert.match(lsp, /id: "csharp"[\s\S]*?binary: "csharp-ls"[\s\S]*?args: &\["server", "--stdio"\]/);
  assert.match(lsp, /id: "fsharp"[\s\S]*?binary: "fsautocomplete"/);
  assert.match(lsp, /AutomaticWorkspaceInit/);
  assert.match(lsp, /id: "julials"[\s\S]*?using LanguageServer; runserver\(\)/);
  assert.match(lsp, /id: "oxlint"[\s\S]*?args: &\["--lsp"\]/);
  assert.match(lsp, /eslint.*custom-only|custom-only: `eslint`/s);
  assert.match(cli, /32 built-in catalog definitions/);
  assert.match(app, /id: "csharp", disabled: true/);
  assert.match(checks, /lsp catalog csharp disabled stated/);
});
