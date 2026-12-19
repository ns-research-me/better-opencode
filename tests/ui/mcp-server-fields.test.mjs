/* Round 261 OpenCode v2 MCP server fields:
 * disabled / oauth:false / cwd apply;
 * protocol/codemode/pool validated with
 * unapplied halves named. Core behaviour is
 * Rust-tested; here wiring + DEMO honesty are
 * pinned as contract (Tauri shell uncompiled
 * on this VM — webkit2gtk/gtk).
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
const core = read("crates/core/src/mcp.rs");
const config = read("crates/core/src/config.rs");
const merged = read("crates/core/src/merged_config.rs");
const checks = read("scripts/check-ui.mjs");

test("core: disabled sticks, oauth:false, cwd, protocol refusal, notes", () => {
  assert.match(core, /either\s*\n?\s*\/\/ spelling's disable sticks|either disable spelling sticks/);
  assert.match(core, /oauth: false.*header\/API-key|header\/API-key spelling/);
  assert.match(core, /pub fn resolve_cwd/);
  assert.match(core, /protocol 2026-07-28 requires/);
  assert.match(core, /codemode:true is not applied/);
  assert.match(core, /pool:true is not applied/);
  assert.match(core, /protocol:auto — no server\/discover probe/);
});

test("config: v2 spellings load, import, inspect, round-trip", () => {
  assert.match(config, /impl<'de> Deserialize<'de> for McpServerConfig/);
  assert.match(config, /oauth is not an object or false/);
  assert.match(config, /command is not a string or string array/);
  assert.match(config, /"disabled",\s*\n\s*"cwd",/);
  assert.match(config, /pub fn effective_enabled/);
  assert.match(merged, /Round 261: a local `cwd` may carry/);
});

test("cli + shell: cwd at connect, fields on listings, disabled refuses", () => {
  assert.match(cli, /server\.resolve_cwd\(root\)/);
  assert.match(cli, /oauth=disabled/);
  assert.match(cli, /"oauth_disabled": s\.oauth_disabled/);
  assert.match(shell, /server\.resolve_cwd\(&root\)/);
  assert.match(shell, /standing \\\n?\s*do-not-connect switch|do-not-connect switch, so the desktop will not/);
  assert.match(shell, /notes: Vec<String>/);
});

test("ui: notes on cards, oauth-off label, DEMO disabled card", () => {
  assert.match(app, /OAuth off/);
  assert.match(app, /entry\.notes/);
  assert.match(app, /id: "acme-off"/);
  assert.match(app, /codemode:true is not applied/);
  assert.match(app, /disabled\/oauth:false\/cwd apply/);
  assert.match(checks, /mcp codemode note stated/);
  assert.match(checks, /mcp pool note stated/);
});
