/* Round 242 command `agent:` / `subtask:` apply
 * (OpenCode parity row 4 improves): a primary/all
 * agent governs the turn, a subagent agent or
 * subtask:true runs as a deterministic read-only
 * child before the primary turn (not a background
 * child session), subtask:false forces the current
 * session, mode loads its built-in override, and
 * an unknown/disabled command agent refuses by
 * name. Core resolution is Rust-tested; here the
 * CLI/shell/UI wiring + DEMO honesty are pinned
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const commands = read("crates/core/src/commands.rs");
const agents = read("crates/core/src/agents.rs");
const checks = read("scripts/check-ui.mjs");

test("core: subtask parses, resolution shapes + refusals", () => {
  for (const needle of [
    "pub subtask: Option<bool>",
    "subagent wins over subtask",
    "command_agent_resolution_primary_child_and_refusals",
    "pub fn resolve_command_agent(",
    "CommandAgentPlan::Child",
    "CommandAgentPlan::Primary",
    "is not defined",
    "not a background",
  ]) {
    assert.ok(commands.includes(needle) || agents.includes(needle), needle);
  }
  assert.ok(!commands.includes("is not applied (commands run"));
  assert.ok(!commands.includes("not supported (commands run as a"));
});

test("CLI: swap recomputes, explicit --agent wins, child injected", () => {
  for (const needle of [
    "resolve_command_agent(",
    "sampling_before_agent",
    "provider_before_agent",
    "explicit_max_steps",
    "explicit --agent",
    "command_child",
    '"command_agent": command_agent_report',
    "read-only child run before the primary turn (subtask",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
});

test("shell: swap + child + DTO fields, before storage", () => {
  for (const needle of [
    "resolve_command_agent(",
    "sampling_before_agent",
    "from_command",
    "agent_shape",
    "subtask: c.subtask",
    "command_child",
  ]) {
    assert.ok(shell.includes(needle), needle);
  }
});

test("UI: list meta, turn notes, DEMO scene pinned", () => {
  for (const needle of [
    "subtask: read-only child",
    "subtask: false (current session)",
    "as a read-only child before the primary turn",
    "as the primary agent",
    "command agent, ",
    'scene === "commands-agent"',
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  for (const needle of [
    "commands-agent scene is DEMO-labelled",
    "audit subtask false stated",
    "deep subtask child stated",
  ]) {
    assert.ok(checks.includes(needle), needle);
  }
});
