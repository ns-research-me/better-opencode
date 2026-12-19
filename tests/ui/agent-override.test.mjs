/* Round 225 built-in agent override (OpenCode
 * parity row 2, rows 3/13 improve): build/plan/task
 * Markdown/JSON definitions replace the built-in
 * with a forced role, apply automatically to
 * Default turns in their mode (CLI + desktop),
 * project overrides tighten-only and cannot
 * redirect the model, task override governs
 * generic delegation/@task. Core behaviour is
 * Rust-tested; here the picker/@menu helpers and
 * DEMO mirror run for real and wiring is pinned
 * as contract (Tauri shell uncompiled on this VM
 * — webkit2gtk/gtk).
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
const core = read("crates/core/src/agents.rs");
const subagent = read("crates/core/src/subagent.rs");
const checks = read("scripts/check-ui.mjs");

const slice = (from, to) => app.slice(app.indexOf(from), app.indexOf(to));
const usableSrc = slice("function usableCustomAgents", "function selectedCustomAgent");
const usable = new Function("state", usableSrc + "\nreturn usableCustomAgents;");
const mentionSrc = slice("function mentionableAgents", "async function ensureProjectFiles");
const mentionable = new Function(
  "state", "builtinOverride",
  mentionSrc + "\nreturn mentionableAgents;");
const builtinSrc = slice("function builtinOverride", "function selectedCustomAgent");
const builtinOverride = new Function(
  "state", builtinSrc + "\nreturn builtinOverride;");

test("picker excludes overrides; Default names the build override", () => {
  const state = { customAgents: [
    { name: "build", kind: "primary", disabled: false, hidden: false, overrides_builtin: true },
    { name: "plan", kind: "primary", disabled: false, hidden: false, overrides_builtin: true },
    { name: "task", kind: "subagent", disabled: false, hidden: false, overrides_builtin: true },
    { name: "reviewer", kind: "primary", disabled: false, hidden: false, overrides_builtin: false },
  ] };
  assert.deepEqual(usable(state)().map((a) => a.name), ["reviewer"]);
  assert.equal(builtinOverride(state)("build").name, "build");
  assert.ok(app.includes('" (build override)"'));
  assert.ok(app.includes('" (build disabled)"'));
  assert.ok(app.includes('scene === "agent-override"'));
  assert.ok(checks.includes("scene=agent-override"));
});

test("@ menu shows task override, absent when disabled/hidden", () => {
  const mk = (task) => ({ customAgents: [
    task,
    { name: "scout", kind: "subagent", disabled: false, hidden: false,
      description: "Scout", color: null },
  ] });
  const on = mk({ name: "task", kind: "subagent", disabled: false,
    hidden: false, overrides_builtin: true,
    description: "Terse reports", color: "accent" });
  const names = mentionable(on, builtinOverride(on))();
  assert.deepEqual(names.map((a) => a.name), ["task", "general", "explore", "scout"]);
  assert.equal(names[0].description, "Terse reports");
  for (const bad of [
    { name: "task", kind: "subagent", disabled: true, hidden: false, overrides_builtin: true },
    { name: "task", kind: "subagent", disabled: false, hidden: true, overrides_builtin: true },
  ]) {
    const state = mk(bad);
    assert.deepEqual(
      mentionable(state, builtinOverride(state))().map((a) => a.name),
      ["general", "explore", "scout"]);
  }
  /* Mid-turn picking still only inserts text; it
   * never answers a permission/question prompt. */
  assert.doesNotMatch(
    slice("function mentionableAgents", "// ---------------------------------------------------------------- @mentions"),
    /respond_permission|respond_question/);
});

test("core: forced role, inheritance, mode resolution, disable", () => {
  for (const needle of [
    "BUILTIN_AGENT_NAMES",
    "overrides_builtin",
    "effective_agents",
    "resolve_primary_agent_for_mode",
    "PlanCustom",
    "the built-in role cannot be changed",
    "builtin_names_override_with_forced_role",
    "builtin_override_resolution_modes_and_disable",
  ]) assert.ok(core.includes(needle), needle);
  assert.ok(subagent.includes("task_override"));
  assert.ok(subagent.includes(
    "task_override_applies_to_generic_delegation_and_disable_refuses"));
});

test("CLI + shell: automatic override, model guard, DTO flags", () => {
  for (const needle of [
    "resolve_primary_agent_for_mode(&catalog, chat.agent.as_deref(), chat.plan)",
    "project_override_redirect",
    "automatically-applied project agent cannot",
    '"overrides_builtin": agent.overrides_builtin()',
    '"agent_overrides_builtin"',
    "builtin_override_applies_automatically_and_disabled_refuses",
    "effective_agents(&catalog)",
  ]) assert.ok(cli.includes(needle), needle);
  for (const needle of [
    "resolve_primary_agent_for_mode(",
    "mode.is_plan()",
    "PrimaryAgentSelection::PlanCustom",
    "overrides_builtin: agent.overrides_builtin()",
    "overrides_builtin: a.overrides_builtin()",
  ]) assert.ok(shell.includes(needle), needle);
});

test("DEMO honesty: overrides labelled, simulated", () => {
  for (const needle of [
    "Project build override: bash asks, tests first (DEMO)",
    "User plan override: read-only, cite files (DEMO)",
    "Global task override: terse read-only reports (DEMO)",
    "DEMO: built-in override simulated — no prompt ran",
    "(built-in override, ",
  ]) assert.ok(app.includes(needle), needle);
});
