/* Round 300 nested agent discovery (OpenCode
 * parity row 2): a nested path becomes part of
 * the agent ID — .opencode/agents/team/reviewer.md
 * is `team/reviewer` in the picker, @mention,
 * --agent, command agent: and default_agent.
 * Core discovery/trust/bounds are Rust-tested;
 * here the DEMO staging + mention mirror run for
 * real and the wiring is pinned as contract
 * (Tauri shell uncompiled on this VM —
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
const cli = read("crates/cli/src/main.rs");
const coreAgents = read("crates/core/src/agents.rs");
const coreCommands = read("crates/core/src/commands.rs");
const checks = read("scripts/check-ui.mjs");

const slice = (from, to) => app.slice(app.indexOf(from), app.indexOf(to));
const demoSrc = slice("const DEMO_AGENTS", "/* DEMO project context") +
  slice("function demoAgentMentions", "function demoInvoke");
const demoAgentMentions = new Function(
  demoSrc + "\nreturn demoAgentMentions;")();

test("core: nested scan derives slash IDs, bounds named", () => {
  for (const needle of [
    "nested_agent_id",
    "collect_agent_files",
    "MAX_AGENT_NESTING",
    "MAX_AGENT_DIRS_SCANNED",
    "MAX_AGENT_FILES_SCANNED",
    "nested_agent_discovery_ids_precedence_and_trust",
    "nested_agent_bounds_are_named_not_silent",
    "nested_symlinked_agent_dirs_are_not_followed",
    "symlinked agent files/directories are not loaded",
  ]) {
    assert.ok(coreAgents.includes(needle), needle);
  }
  /* The round-298 "nested not discovered" limit
   * is gone. */
  assert.ok(!coreAgents.includes(
    "nested agent directories are not discovered"));
  /* Command agent: accepts the slash ID and
   * refuses unusable values unrepeated. */
  assert.ok(coreCommands.includes('Some("team/reviewer")'));
  assert.ok(!coreCommands.includes("ignored mode/agent value {value"));
});

test("DEMO stages team/reviewer nested, labelled; mention mirror", () => {
  const demo = slice("const DEMO_AGENTS", "/* DEMO project context");
  assert.ok(demo.includes('name: "team/reviewer"'));
  assert.ok(demo.includes(
    "nested agents/team/reviewer.md (DEMO)"));
  assert.ok(demo.includes(
    "~/projects/parser/.opencode/agents/team/reviewer.md (DEMO)"));
  const ok = demoAgentMentions("@team/reviewer check the parser");
  assert.deepEqual(ok.mentions.map((m) => m.name), ["team/reviewer"]);
  assert.match(ok.mentions[0].detail, /DEMO: simulated/);
  /* A slash token naming no agent stays a file. */
  assert.deepEqual(
    demoAgentMentions("explain @src/main.rs").mentions, []);
  assert.match(demoAgentMentions("@team/reviewer").error, /needs a task/);
});

test("CLI: --agent slash ID parses, refusal unrepeated; checks pin DEMO", () => {
  assert.ok(cli.includes('Some("team/reviewer")'));
  assert.ok(cli.includes("not a valid agent ID"));
  assert.ok(!cli.includes("--agent name {name:?}"));
  assert.ok(checks.includes("nested agent offered"));
  assert.ok(checks.includes("nested agent source path is the nested file"));
});
