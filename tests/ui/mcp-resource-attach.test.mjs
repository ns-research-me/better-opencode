/* Round 248 MCP resource @ attach (OpenCode parity
 * row 11): @<server>:<uri> mentions fetch resources/read
 * for listed URIs only, content joins the turn under a
 * provenance header, stored text stays as typed.
 * Core/CLI behaviour is Rust-tested; here the DEMO data
 * and wiring contracts are pinned (Tauri shell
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/mcp_client.rs");
const mentions = read("crates/core/src/mentions.rs");
const checks = read("scripts/check-ui.mjs");

test("DEMO resource mirrors the shell DTO, labelled simulated", () => {
  assert.match(app, /mcp_resources: \[/);
  assert.match(app, /uri: "memo:\/\/parser-notes"/);
  assert.match(app, /scene === "mcp-resource-attach"/);
  assert.match(app, /server was contacted and no prompt ran/);
  assert.match(checks, /mcp resource mention item/);
});

test("core contract: mention parse, provenance render, caps", () => {
  assert.match(mentions, /pub fn parse_resource_mentions/);
  assert.match(mentions, /pub struct McpResourceMention/);
  assert.match(core, /pub fn render_resource_attach/);
  assert.match(core, /attached by the user/);
  assert.match(core, /untrusted data/);
});

test("CLI contract: listed-only, no-mcp refuses, dry-run no contact", () => {
  assert.match(cli, /async fn fetch_mcp_resources/);
  assert.match(cli, /does not list that resource/);
  assert.match(cli, /--no-mcp refuses to contact server/);
  assert.match(cli, /would_fetch_not_contacted/);
  assert.match(cli, /mcp_resource_mention_fetch_against_fake_stdio_server/);
});

test("shell + menu contract: snapshot, DTO, connected-only fetch", () => {
  assert.match(shell, /resources: Vec<mcp::McpResourceInfo>/);
  assert.match(shell, /mcp_resources: Vec<McpResourceListDto>/);
  assert.match(shell, /installed but not connected in the desktop app/);
  assert.match(shell, /render_resource_attach/);
  assert.match(app, /kind: "resource"/);
  assert.match(app, /state\.mcpResources/);
});
