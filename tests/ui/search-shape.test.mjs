/* Round 354 remaining-tool shape (OpenCode parity
 * rows 12/20/27/42/43): search/glob/grep, git_status/
 * git_diff, bash, web_search and lsp_diagnostics
 * refuse unknown/junk arguments by name (values
 * un-echoed, nothing run), MCP agent arguments must
 * be an object and catalog uri/name/arguments are
 * strict, and gate resources are pinned for every
 * remaining tool (bash command, git path, LSP
 * operation/file + diagnostics path/language, MCP
 * tool name / catalog uri / prompt name) so a benign
 * description cannot smuggle a denied call. Core
 * behaviour is Rust-tested; here the wiring is
 * pinned as contract (Tauri shell uncompiled on
 * this VM — webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const tools = read("crates/core/src/tools.rs");
const web = read("crates/core/src/web.rs");
const lsp = read("crates/core/src/lsp.rs");
const mcp = read("crates/core/src/mcp_client.rs");
const agent = read("crates/core/src/agent.rs");
const shell = read("src-tauri/src/main.rs");

test("core contract: strict shapes refuse by name, nothing widened", () => {
  for (const tool of ["search", "glob", "grep", "git_status", "git_diff", "bash"]) {
    assert.match(tools, new RegExp(`refuse_unknown_args\\(\\s*"${tool}"`), tool);
  }
  assert.match(tools, /opt_path_strict/);
  assert.match(tools, /argument 'path' must be a string/);
  assert.match(tools, /must be a non-negative integer/);
  assert.match(tools, /argument 'command' must not be empty/);
  assert.doesNotMatch(tools, /output_mode must be .*got/);
  assert.match(web, /refuse_unknown_args\("web_search"/);
  assert.match(lsp, /refuse_unknown_args\(\s*"lsp_diagnostics"/);
  assert.match(mcp, /arguments must be a JSON object/);
  assert.match(mcp, /must be an object of strings/);
});

test("core contract: gate resources pinned, labels never match", () => {
  assert.match(agent, /gate_resources_pin_remaining_tools_not_labels_or_json/);
  assert.match(agent, /starts_with\("mcp__"\)/);
  assert.match(agent, /lsp_diagnostics \[\{language\}\]/);
  assert.match(agent, /LspOperation::from_name/);
});

test("shell contract: MCP modal appends arguments display-only", () => {
  assert.match(shell, /call\.name\.starts_with\("mcp__"\)/);
  assert.match(shell, /display only, like\s*\n\s*\/\/ the task description below/);
});

test("screenshot script asserts refusals before rendering", () => {
  const script = read("scripts/screenshot-search-shape.mjs");
  assert.match(script, /env refusal still ran the bash command/);
  assert.match(script, /search: unknown argument 'regex'/);
  assert.match(script, /search-shape\.png/);
});
