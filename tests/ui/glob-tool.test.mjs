/* Round 344: OpenCode `glob` tool — read-only
 * pattern/path/hidden/limit file finder beside
 * `search`, offered in plan mode and subagent
 * children, permission-gated by the existing
 * `search` gate, and disabled together with
 * search by any search-family tools key. */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const tools = readFileSync(
  new URL("../../crates/core/src/tools.rs", import.meta.url), "utf8");
const agents = readFileSync(
  new URL("../../crates/core/src/agents.rs", import.meta.url), "utf8");
const agent = readFileSync(
  new URL("../../crates/core/src/agent.rs", import.meta.url), "utf8");
const cli = readFileSync(
  new URL("../../crates/cli/src/main.rs", import.meta.url), "utf8");
const shot = readFileSync(
  new URL("../../scripts/screenshot-glob-tool.mjs", import.meta.url), "utf8");

test("core registers a read-only glob tool with documented args", () => {
  assert.match(tools, /pub struct GlobTool;/);
  assert.match(tools, /registry\.register\(Box::new\(GlobTool\)\);/);
  assert.match(tools, /"hidden": \{"type": "boolean"/);
  assert.match(tools, /"limit": \{"type": "integer"/);
  assert.match(tools, /glob_finds_paths_hidden_limit_and_refusals/);
  assert.match(tools, /Brace expansion/);
});

test("glob checks the search gate and disables with search", () => {
  assert.match(agent, /"grep" \| "glob" \| "list" => "search"/);
  assert.match(agents, /search_family_tool_keys_name_search_glob_and_grep/);
  assert.match(agents, /"grep"\.to_string\(\)/);
});

test("CLI allowlist table names glob read-only; screenshot is real CLI", () => {
  assert.match(cli, /\("glob", true\)/);
  assert.match(shot, /glob-tool\.png/);
  assert.match(shot, /tools: only glob, search/);
  assert.match(shot, /refusing to render/);
});
