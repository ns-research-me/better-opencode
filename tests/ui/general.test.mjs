/* Round 245 General full-access subagent
 * (OpenCode parity row 3): @general / task
 * delegation / command agent: general run a
 * full-access child (edit/bash/web) only in a
 * Build parent turn with the parent approval
 * gate as final authority; Plan/no-gate refuse,
 * runs serialize, no MCP/question/todo/nesting.
 * Core behaviour is Rust-tested; here the @
 * menu/DEMO helpers run for real and the
 * CLI/shell wiring is pinned as contract (Tauri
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

test("@ menu offers @general full-access, override governs", () => {
  const menu = mentionableAgents({ customAgents: [] })();
  const general = menu.find((a) => a.name === "general");
  assert.ok(general, JSON.stringify(menu));
  assert.match(general.description, /full-access.*gated edit\/bash, Build only/);
  const overridden = { customAgents: [
    { name: "general", kind: "subagent", disabled: true, hidden: false,
      overrides_builtin: true, description: "Off", color: null },
  ] };
  assert.ok(!mentionableAgents(overridden)().some((a) => a.name === "general"));
  assert.match(app, /@general is the full-access built-in/);
  assert.match(checks, /general agent in menu/);
});

test("DEMO mirror invokes @general, labels simulated", () => {
  const ok = demoAgentMentions("@general fix the parser test");
  assert.deepEqual(ok.mentions.map((m) => m.name), ["general"]);
  assert.match(ok.mentions[0].detail, /DEMO: simulated/);
  assert.match(demoAgentMentions("@general").error, /needs a task/);
});

test("core contract: fail-closed full-access child", () => {
  assert.match(coreAgents, /is_general_subagent_name/);
  assert.match(coreSubagent, /with_parent_mode/);
  assert.match(coreSubagent, /parent_mode: AgentMode::Plan/);
  assert.match(coreSubagent, /general_lock/);
  assert.match(coreSubagent, /forward_mutations/);
  assert.match(coreSubagent, /inherit_context/);
  assert.match(coreSubagent, /full-access, permission-gated/);
});

test("CLI/shell contract: parent mode + context inherited", () => {
  assert.match(cli, /\.with_parent_mode\(mode\)/);
  assert.match(shell, /\.with_parent_mode\(mode\)/);
  assert.match(cli, /registry\.context\(\)\.clone\(\)/);
  assert.match(shell, /registry\.context\(\)\.clone\(\)/);
  assert.match(cli, /"builtin_count": 9/);
});
