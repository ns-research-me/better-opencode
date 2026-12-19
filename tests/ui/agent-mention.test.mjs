/* Round 220 @agent mention invocation (OpenCode
 * parity rows 2 + 3): bare @name runs a subagent/all
 * custom agent (or built-in @task) read-only before
 * the primary turn, in CLI and desktop; the @ menu
 * offers agents first, outcome chips report what
 * ran, and the DEMO mirror refuses like core. Core
 * parsing/child behaviour is Rust-tested; here the
 * menu/DEMO helpers run for real and the shell/CLI
 * wiring is pinned as contract (Tauri shell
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
const coreAgents = read("crates/core/src/agents.rs");
const coreSubagent = read("crates/core/src/subagent.rs");
const checks = read("scripts/check-ui.mjs");

const slice = (from, to) => app.slice(app.indexOf(from), app.indexOf(to));
const demoSrc = slice("const DEMO_AGENTS", "/* DEMO project context") +
  slice("function demoAgentMentions", "function demoInvoke");
const demoAgentMentions = new Function(
  demoSrc + "\nreturn demoAgentMentions;")();
const mentionableSrc = slice("function builtinOverride", "function selectedCustomAgent") +
  slice("function mentionableAgents", "async function ensureProjectFiles");
const mentionableAgents = new Function("state",
  mentionableSrc + "\nreturn mentionableAgents;");

test("@ menu offers invocable agents first, hidden/disabled/primary out", () => {
  const state = { customAgents: [
    { name: "reviewer", kind: "primary", disabled: false, hidden: false, description: "R" },
    { name: "docs", kind: "all", disabled: false, hidden: false, description: "D" },
    { name: "scout", kind: "subagent", disabled: false, hidden: false, description: "S" },
    { name: "off", kind: "subagent", disabled: true, hidden: false, description: "O" },
    { name: "quiet", kind: "subagent", disabled: false, hidden: true, description: "Q" },
  ] };
  assert.deepEqual(mentionableAgents(state)().map((a) => a.name),
    ["task", "general", "explore", "scout", "docs"]);
  assert.match(app, /scene === "agent-mention"/);
  assert.match(checks, /scene=agent-mention/);
  /* Picking inserts text only; the menu never
   * answers a waiting permission/question prompt. */
  const menuSrc = slice("async function updateMentionMenu", "function moveMentionSelection");
  assert.match(menuSrc, /state\.pendingPermission \|\| state\.pendingQuestion/);
  assert.doesNotMatch(slice("function pickMention", "/* Round 89"),
    /respond_permission|respond_question|answerPermission|answerQuestion/);
});

test("DEMO mirror invokes, refuses by name, labels simulated", () => {
  const ok = demoAgentMentions("@scout check @src/main.rs");
  assert.deepEqual(ok.mentions.map((m) => m.name), ["scout"]);
  assert.match(ok.mentions[0].detail, /DEMO: simulated/);
  assert.deepEqual(
    demoAgentMentions("@task and @docs-writer go").mentions.map((m) => m.name),
    ["task", "docs-writer"]);
  assert.deepEqual(demoAgentMentions("explain @src/main.rs").mentions, []);
  assert.deepEqual(demoAgentMentions('attach @"scout" please').mentions, []);
  assert.match(demoAgentMentions("@reviewer go").error, /primary-only/);
  assert.match(demoAgentMentions("@off go").error, /disabled/);
  assert.match(demoAgentMentions("@build go").error, /primary agent/);
  assert.match(demoAgentMentions("@scout").error, /needs a task/);
});

test("chips and events: agent outcomes render beside file outcomes", () => {
  assert.match(app, /case "agent_mentions":/);
  assert.match(app, /result\.agent_mentions/);
  assert.match(app, /subagent report included/);
  assert.match(app, /agent_mentions: demoMentionsPlan\.mentions/);
  assert.match(app, /agent_mentions: demoMentionsPlan2\.mentions/);
});

test("shell contract: resolve first, pre-run, outcomes, typed restore", () => {
  assert.match(shell, /parse_agent_mentions\(&effective_prompt, &agent_catalog\)\?/);
  assert.match(shell, /expand_mentions_excluding\(/);
  assert.match(shell, /execute_mentioned\(&ctx, &mention\.name, &child_prompt\)/);
  assert.match(shell, /with_custom_agents\(agent_catalog\.agents\.clone\(\)\)/);
  assert.match(shell, /"type": "agent_mentions"/);
  assert.match(shell, /agent_mentions: agent_mention_outcomes\.clone\(\)/);
  assert.match(shell, /user\.content = content\.clone\(\)/);
  /* Deny rule refuses; mention raises no prompt. */
  assert.match(shell, /a permission rule denies task/);
});

test("CLI contract: validate, preview, pre-run, JSON event", () => {
  assert.match(cli, /fn validate_agent_mentions\(/);
  assert.match(cli, /parse_agent_mentions\(&prompt_for_model, &agent_catalog\)/);
  assert.match(cli, /"agent_mentions": agent_mentions_json\(&agent_mentions, &app_config, &sampling, &resolved\.preset\.id, &model\)/); /* rounds 277/278 sampling+variant plan */
  assert.match(cli, /execute_mentioned\(&ctx, &mention\.name, &child_prompt\)/);
  assert.match(cli, /"type": "agent_mentions"/);
  assert.match(cli, /with_custom_agents\(agent_catalog\.agents\.clone\(\)\)/);
});

test("core contract: parse, layered overlay, named child", () => {
  assert.match(coreAgents, /pub fn parse_agent_mentions\(/);
  assert.match(coreAgents, /pub fn resolve_subagent_agent\(/);
  assert.match(coreAgents, /MAX_AGENT_MENTIONS: usize = 4/);
  assert.match(coreSubagent, /pub async fn execute_mentioned\(/);
  assert.match(coreSubagent, /layered\(agent\.permission_overlay\(\)\)/);
  assert.match(coreSubagent, /unknown task argument/);
});
