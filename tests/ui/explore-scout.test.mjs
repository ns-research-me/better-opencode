/* Round 244 Explore/Scout built-in subagents
 * (OpenCode parity row 3): @explore/@scout and
 * task-tool delegation run read-only children with
 * permission-gated web tools; generic/custom
 * children stay web-free; overrides replace the
 * built-ins. Core behaviour is Rust-tested; here
 * the @ menu/DEMO helpers run for real and the
 * CLI/shell approval-forwarding wiring is pinned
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

test("@ menu offers task/general/explore/scout built-ins, override governs", () => {
  const empty = { customAgents: [] };
  assert.deepEqual(mentionableAgents(empty)().map((a) => a.name),
    ["task", "general", "explore", "scout"]);
  const overridden = { customAgents: [
    { name: "scout", kind: "subagent", disabled: false, hidden: false,
      overrides_builtin: true, description: "My scout", color: "info" },
    { name: "explore", kind: "subagent", disabled: true, hidden: false,
      overrides_builtin: true, description: "Off", color: null },
  ] };
  const menu = mentionableAgents(overridden)();
  assert.deepEqual(menu.map((a) => a.name), ["task", "general", "scout"]);
  assert.equal(menu[2].description, "My scout");
  /* Picker never offers the subagent built-ins. */
  assert.match(app, /"task", "general", "explore", "scout"\]\.includes\(a\.name\)/);
});

test("DEMO mirror invokes @explore/@scout, labels simulated", () => {
  const ok = demoAgentMentions("@explore find the parser entry points");
  assert.deepEqual(ok.mentions.map((m) => m.name), ["explore"]);
  assert.match(ok.mentions[0].detail, /DEMO: simulated/);
  assert.deepEqual(
    demoAgentMentions("@scout check upstream docs").mentions.map((m) => m.name),
    ["scout"]);
  assert.match(demoAgentMentions("@explore").error, /needs a task/);
  assert.match(app, /@explore is the other built-in/);
  assert.match(checks, /scene=agent-mention/);
});

test("core contract: built-ins, web child, forwarded approval", () => {
  assert.match(coreAgents, /"scout",\s+"title",\s+"compaction",\s+"summary"/);
  assert.match(coreAgents, /is_web_subagent_name/);
  assert.match(coreSubagent, /with_approval_gate/);
  assert.match(coreSubagent, /allow_in_plan\(&\["web_fetch", "web_search"\]\)/);
  assert.match(coreSubagent, /approval_lock/);
  assert.match(coreSubagent, /no managed/);
});

test("CLI/shell contract: parent gate attached to task tool", () => {
  assert.match(cli, /\.with_approval_gate\(/);
  assert.match(shell, /\.with_approval_gate\(/);
  assert.match(cli, /"builtin_count": 9/);
});
