/* Round 345: OpenCode `grep` tool — read-only
 * regex/literal/caseSensitive/include/path/limit
 * content search beside literal `search` and
 * `glob`, offered in plan mode and subagent
 * children, permission-gated by the existing
 * `search` gate with the pattern as resource,
 * and disabled together with search/glob by any
 * search-family tools key. */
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
const subagent = readFileSync(
  new URL("../../crates/core/src/subagent.rs", import.meta.url), "utf8");
const shot = readFileSync(
  new URL("../../scripts/screenshot-grep-tool.mjs", import.meta.url), "utf8");

test("core registers a read-only grep tool with documented args", () => {
  assert.match(tools, /pub struct GrepTool;/);
  assert.match(tools, /registry\.register\(Box::new\(GrepTool\)\);/);
  assert.match(tools, /"caseSensitive": \{"type": "boolean"/);
  assert.match(tools, /"literal": \{"type": "boolean"/);
  assert.match(tools, /"include": \{"type": "string"/);
  assert.match(tools, /grep_regex_literal_include_case_and_limit/);
  assert.match(tools, /grep_refusals_never_echo_the_pattern/);
  assert.match(tools, /linear time/);
});

test("grep checks the search gate, pattern detail, disables with family", () => {
  assert.match(agent, /"grep" \| "glob" \| "list" => "search"/);
  assert.match(agent, /matches!\(call\.name\.as_str\(\), "search" \| "grep" \| "glob"\)/);
  assert.match(agents, /search_family_tool_keys_name_search_glob_and_grep/);
  assert.match(subagent, /"search",\s+"glob",\s+"grep",\s+"git_status"/);
});

test("CLI allowlist table names grep read-only; screenshot is real CLI", () => {
  assert.match(cli, /\("grep", true\)/);
  assert.match(shot, /grep-tool\.png/);
  assert.match(shot, /tools: only grep, glob, search/);
  assert.match(shot, /refusing to render/);
});
