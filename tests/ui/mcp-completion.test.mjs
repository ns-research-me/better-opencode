/* Round 250 MCP argument completion (OpenCode parity
 * row 11): a server advertising `completions` suggests
 * values for a prompt argument or resource-template
 * variable while typing (completion/complete, previous
 * arguments as context); picking one only fills the
 * composer. Core/CLI behaviour is Rust-tested; here the
 * DEMO data and wiring contracts are pinned (Tauri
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
const core = read("crates/core/src/mcp_client.rs");
const checks = read("scripts/check-ui.mjs");

test("DEMO completion mirrors the shell DTO, labelled simulated", () => {
  assert.match(app, /mcp_completion_servers: \["filesystem"\]/);
  assert.match(app, /mcp_prompt: \{ server_id: "filesystem", prompt_name: "summarize"/);
  assert.match(app, /supports_completions: m\.id === "filesystem"/);
  assert.match(app, /case "mcp_complete"/);
  assert.match(app, /scene === "mcp-completion"/);
  assert.match(checks, /mcp completion suggestion/);
});

test("core contract: capability-gated, cleaned, context carried", () => {
  assert.match(core, /pub enum McpCompletionRef/);
  assert.match(core, /pub fn parse_completion_result/);
  assert.match(core, /"completion\/complete"/);
  assert.match(core, /does not advertise completions/);
  assert.match(core, /completion_prompt_and_resource_refs_with_context/);
  assert.match(core, /completion_refuses_without_capability_or_valid_input/);
});

test("CLI contract: complete verb, check reports the capability", () => {
  assert.match(cli, /McpArgs::Complete/);
  assert.match(cli, /boc mcp complete/);
  assert.match(cli, /supports_completions/);
  assert.match(cli, /completions: advertised/);
  assert.match(cli, /mcp_complete_against_fake_stdio_server/);
});

test("shell + composer contract: connected-only, snapshot-bound, pick fills only", () => {
  assert.match(shell, /async fn mcp_complete\(/);
  assert.match(shell, /mcp_completion_servers: Vec<String>/);
  assert.match(shell, /did not list that \{kind\}/);
  assert.match(app, /function mcpCompletionContext\(\)/);
  assert.match(app, /async function updateMcpCompletionMenu/);
  assert.match(app, /kind: "mcp-completion"/);
  assert.match(app, /MCP completion/);
  assert.match(app, /only fills the composer/);
});
