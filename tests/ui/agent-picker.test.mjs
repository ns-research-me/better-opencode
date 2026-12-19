/* Round 219 desktop custom-agent picker (OpenCode parity
 * row 2): Markdown agents discovered by the shell
 * (list_custom_agents) are pickable in the composer;
 * prompt/steps/temperature/top_p/permission/tools apply
 * in run_turn, the Plan/Build toggle still decides
 * read-only vs full tools, and the model picker wins
 * over the agent's model (choosing an agent switches
 * the picker visibly when its model is listed). Core
 * selection validation is Rust-tested; here the picker
 * helpers and the DEMO mirror run for real and the
 * UI/shell wiring is pinned as contract (the Tauri
 * shell cannot compile on this VM — webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const html = read("ui/index.html");
const i18n = read("ui/i18n.js");
const shell = read("src-tauri/src/main.rs");
const core = read("crates/core/src/agents.rs");
const perms = read("crates/core/src/permissions.rs");
const checks = read("scripts/check-ui.mjs");

const slice = (from, to) => app.slice(app.indexOf(from), app.indexOf(to));
const usableSrc = slice("function usableCustomAgents", "function selectedCustomAgent");
const usable = new Function("state", usableSrc + "\nreturn usableCustomAgents;");
const pickerIdSrc = slice("function agentModelPickerId", "function setAgent");
const pickerId = new Function("state", pickerIdSrc + "\nreturn agentModelPickerId;");
const demoSrc = slice("const DEMO_AGENTS", "/* DEMO project context") +
  slice("function demoCustomAgent", "function demoInvoke");
const demoCustomAgent = new Function(
  demoSrc + "\nreturn demoCustomAgent;")();

test("picker offers Default + usable primary agents only", () => {
  const state = { customAgents: [
    { name: "reviewer", kind: "primary", disabled: false, hidden: false },
    { name: "docs", kind: "all", disabled: false, hidden: false },
    { name: "scout", kind: "subagent", disabled: false, hidden: false },
    { name: "off", kind: "all", disabled: true, hidden: false },
    { name: "quiet", kind: "all", disabled: false, hidden: true },
  ] };
  assert.deepEqual(usable(state)().map((a) => a.name), ["reviewer", "docs"]);
  assert.match(html, /id="agent-select"/);
  assert.match(app, /invoke\("list_custom_agents"/);
  assert.match(app, /case "list_custom_agents":/);
  assert.match(app, /scene === "agent"/);
  assert.match(checks, /scene=agent/);
  /* EN + AR chrome for the picker. */
  assert.equal((i18n.match(/agentTitle:/g) || []).length, 2);
  assert.equal((i18n.match(/agentDefault:/g) || []).length, 2);
});

test("agent model switches the picker only when listed", () => {
  const state = { models: [
    { id: "inferway::qwen-x" }, { id: "opencode-zen::" }] };
  const fn = pickerId(state);
  assert.equal(fn({ model: "inferway/qwen-x" }), "inferway::qwen-x");
  assert.equal(fn({ model: "inferway::qwen-x" }), "inferway::qwen-x");
  /* Unlisted / malformed models never guess a switch. */
  assert.equal(fn({ model: "inferway/other" }), null);
  assert.equal(fn({ model: "nope" }), null);
  assert.equal(fn({ model: null }), null);
  assert.equal(fn(null), null);
});

test("DEMO mirror refuses like core, reports counts only", () => {
  /* Round 229: Default runs the DEMO default_agent
   * (reviewer); explicit build/plan resolve the
   * DEMO built-in override for the mode. */
  assert.equal(demoCustomAgent(null).dto.name, "reviewer");
  assert.equal(demoCustomAgent(null).dto.from_default, true);
  assert.equal(demoCustomAgent("build").dto.overrides_builtin, true);
  assert.equal(demoCustomAgent(null, "plan").dto.name, "plan");
  assert.equal(demoCustomAgent("build").dto.name, "build");
  assert.match(demoCustomAgent("task").error, /subagent-only/);
  assert.match(demoCustomAgent("scout").error, /subagent-only/);
  assert.match(demoCustomAgent("off").error, /disabled/);
  assert.match(demoCustomAgent("nope").error, /unknown agent/);
  const ok = demoCustomAgent("Reviewer").dto;
  assert.equal(ok.name, "reviewer");
  assert.equal(ok.permission_rules, 2);
  assert.deepEqual(ok.tools_disabled, ["bash"]);
  assert.equal(ok.model_applied, false);
  assert.match(ok.warnings.join(" "), /DEMO/);
  /* No prompt body or permission pattern in the DTO. */
  assert.equal("prompt" in ok, false);
});

test("turn wiring: agent sent, queued capture, stale fallback", () => {
  assert.match(app, /agent: state\.agent \|\| null/);
  assert.match(app, /agent: typeof agent === "string" \? agent : state\.agent/);
  assert.match(app, /head\.agent !== state\.agent/);
  assert.match(app, /result\.custom_agent/);
  assert.match(app, /is not available in this /);
  assert.match(app, /storageSet\("boc\.agent", state\.agent\)/);
  /* Mid-turn: picker change is next-turn only, and it
   * never answers a waiting permission/question prompt. */
  assert.match(app, /usable mid-turn \(next turn/);
  assert.doesNotMatch(slice("function setAgent", "// ---------------------------------------------------------------- @mentions"),
    /respond_permission|respond_question|answerPermission|answerQuestion/);
});

test("shell contract: resolve first, apply all, strip overlay", () => {
  assert.match(shell, /fn list_custom_agents\(/);
  assert.match(shell, /list_custom_agents,/);
  assert.match(shell, /resolve_primary_agent_for_mode\(/);
  assert.match(shell, /agent\.system_prompt_section\(\)/);
  assert.match(shell, /with_max_steps\(steps\)/);
  /* Round 230 replaced the direct temperature
   * assignment with apply_sampling (variant/options
   * layering); this contract was stale. */
  assert.match(shell, /agent\.apply_sampling\(&mut sampling, &explicit_sampling\)/);
  /* Round 228: agent map layers over config
   * permission layers in one combined overlay. */
  assert.match(shell, /turn_permission_overlay\(/);
  assert.match(shell, /overlay\.layered\(agent\.permission_overlay\(\)\)/);
  assert.match(shell, /with_overlay\(overlay\)/);
  /* Round 244: gate is Arc-shared with the task
   * tool, so restore clones it back. */
  assert.match(shell, /gate_hook\s*\.gate\(\)\s*\.clone\(\)\s*\.without_overlay\(\)/);
  /* Round 237: registry removal is the agent map
   * composed with the top-level config `tools`
   * map (effective_disabled), and the child
   * allowlist starts from the agent's list then
   * drops globally disabled tools. */
  assert.match(shell, /merged\.tools\.effective_disabled\(name, custom_agent\.as_ref\(\)\)/);
  assert.match(shell, /agent\.child_tool_allowlist\(\)/);
  assert.match(shell, /with_tool_filter\(\s*base/);
  assert.match(shell, /with_permission_overlay\(overlay\)/);
  /* send/edit/regenerate all carry the selection
   * (4 params; round 231 added a 5th in the
   * custom-command list DTO, round 242 a 6th in
   * the custom-command turn DTO). */
  assert.equal((shell.match(/agent: Option<String>,/g) || []).length, 6);
});

test("core contract: shared validation, child narrowing", () => {
  assert.match(core, /pub fn resolve_primary_agent\(/);
  assert.match(core, /pub fn child_tool_allowlist\(/);
  assert.match(core, /pub fn system_prompt_section\(/);
  assert.match(perms, /pub fn without_overlay\(/);
});
