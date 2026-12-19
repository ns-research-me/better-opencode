/* Round 262 MCP OAuth extra fields:
 * callback_port / redirect_uri /
 * auth_server_metadata_url / client_secret
 * apply in desktop sign-in; the secret is
 * in-memory/presence-only and never serialized.
 * Core behaviour is Rust-tested; here wiring +
 * DEMO honesty are pinned as contract (Tauri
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/mcp.rs");
const config = read("crates/core/src/config.rs");
const oauth = read("crates/core/src/oauth.rs");
const merged = read("crates/core/src/merged_config.rs");
const checks = read("scripts/check-ui.mjs");

test("core: callback resolution, listener, metadata fetch", () => {
  assert.match(oauth, /pub fn resolve_oauth_callback/);
  assert.match(oauth, /pub fn bind_configured/);
  assert.match(oauth, /silent ephemeral/);
  assert.match(oauth, /pub async fn fetch_authorization_server_metadata/);
  assert.match(oauth, /auth_server_metadata_url_problem/);
  assert.match(core, /oauth callback_port \{port\}/);
  assert.match(core, /client_secret configured \(value never shown\)/);
});

test("config: secret never serialized, env spellings, import rule", () => {
  assert.match(config, /skip_serializing\)\]\s*\n\s*pub client_secret/);
  assert.match(config, /pub fn resolved_client_secret/);
  assert.match(config, /pub fn signin_problem/);
  assert.match(config, /client_secret_env/);
  assert.match(config, /literal secret in/);
  assert.match(merged, /oauth\.client_secret/);
  assert.match(merged, /has_oauth_client_secret/);
});

test("shell + cli: configured flow and presence-only listings", () => {
  assert.match(shell, /bind_configured\(/);
  assert.match(shell, /fetch_authorization_server_metadata/);
  assert.match(shell, /resolved_client_secret/);
  assert.match(shell, /client_secret: None,/);
  assert.match(cli, /oauth_callback_port=/);
  assert.match(cli, /has_oauth_client_secret/);
});

test("ui: DEMO card notes by port/presence, checks pinned", () => {
  assert.match(app, /oauth callback_port 19876/);
  assert.match(app, /oauth redirect_uri configured/);
  assert.match(app, /oauth auth_server_metadata_url configured/);
  assert.match(app, /oauth client_secret configured \(value never shown\)/);
  assert.match(checks, /mcp oauth callback port stated/);
  assert.match(checks, /mcp oauth client secret stated/);
});
