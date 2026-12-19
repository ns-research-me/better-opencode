/* Round 247 MCP prompt slash commands (OpenCode parity
 * row 11): a connected/installed server's prompt runs as
 * /<server>:<prompt> with arguments in declared order,
 * fetched text becomes the turn prompt under a provenance
 * header, stored text stays as typed. Core/CLI behaviour
 * is Rust-tested; here the DEMO data and wiring contracts
 * are pinned (Tauri shell uncompiled on this VM —
 * webkit2gtk/gtk).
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
const checks = read("scripts/check-ui.mjs");

test("DEMO prompt command mirrors the shell DTO, labelled simulated", () => {
  assert.match(app, /name: "filesystem:summarize"/);
  assert.match(app, /argument_hint: "<path> \[focus\]"/);
  assert.match(app, /source: "MCP prompt \(DEMO\)"/);
  assert.match(app, /scene === "mcp-prompt"/);
  assert.match(app, /server was contacted and no prompt ran/);
  assert.match(checks, /mcp prompt slash item/);
});

test("core contract: mapping order, provenance render, caps", () => {
  assert.match(core, /pub struct McpPromptCommand/);
  assert.match(core, /pub fn map_prompt_arguments/);
  assert.match(core, /pub fn render_prompt_invocation/);
  assert.match(core, /invoked by the user/);
  assert.match(core, /missing required argument/);
  assert.match(core, /prompt truncated at the 64-message/);
});

test("CLI contract: custom wins, no-mcp refuses, dry-run no contact", () => {
  assert.match(cli, /async fn fetch_mcp_prompt/);
  assert.match(cli, /catalog\.get\(&name\)\.is_none\(\) && name\.contains\(':'\)/);
  assert.match(cli, /--no-mcp refuses to contact it/);
  assert.match(cli, /would_fetch_not_contacted/);
  assert.match(cli, /mcp_prompt_slash_fetch_against_fake_stdio_server/);
});

test("shell contract: prompt cache, listing, connected-only fetch", () => {
  assert.match(shell, /prompts: Vec<mcp::McpPromptInfo>/);
  assert.match(shell, /async fn store_mcp_connection/);
  assert.match(shell, /source: "MCP prompt"\.to_string\(\)/);
  assert.match(shell, /installed but not connected in the desktop app/);
  assert.match(shell, /render_prompt_invocation/);
});
