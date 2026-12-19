/* Round 229 default_agent (OpenCode parity rows
 * 2/5/6): the configured primary agent governs a
 * turn with no explicit selection — CLI, desktop
 * picker Default and Settings merged row — while
 * explicit --agent / picker Build opts out and
 * explicit Plan mode wins over a custom default.
 * Core resolution/trust is Rust-tested; here the
 * DEMO mirror runs for real and the UI/shell/CLI
 * wiring is pinned as contract (the Tauri shell
 * cannot compile on this VM — webkit2gtk/gtk).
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
const merged = read("crates/core/src/merged_config.rs");
const config = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

const slice = (from, to) => app.slice(app.indexOf(from), app.indexOf(to));
const demoSrc = slice("const DEMO_AGENTS", "/* DEMO project context") +
  slice("function demoCustomAgent", "function demoInvoke");
const demoCustomAgent = new Function(
  demoSrc + "\nreturn demoCustomAgent;")();
const mergedText = new Function(
  slice("function mergedDefaultAgentText", "function renderProjectContext") +
  "\nreturn mergedDefaultAgentText;")();

test("DEMO mirror: Default runs default_agent, Build opts out, Plan wins", () => {
  const fallback = demoCustomAgent(null).dto;
  assert.equal(fallback.name, "reviewer");
  assert.equal(fallback.from_default, true);
  assert.match(fallback.warnings.join(" "), /default_agent simulated/);
  /* Explicit Build resolves the build override. */
  const build = demoCustomAgent("build").dto;
  assert.equal(build.name, "build");
  assert.equal(build.from_default, false);
  /* Explicit Plan mode wins over the custom default. */
  const plan = demoCustomAgent(null, "plan").dto;
  assert.equal(plan.name, "plan");
  assert.equal(plan.from_default, false);
  /* Explicit custom selection is not from default. */
  assert.equal(demoCustomAgent("docs-writer").dto.from_default, false);
});

test("Settings merged row names default_agent and trust", () => {
  assert.equal(mergedText(null), "default_agent: not configured");
  assert.equal(
    mergedText({ default_agent: "reviewer", default_agent_source: "user" }),
    "default_agent: reviewer (from user)");
  assert.match(
    mergedText({ default_agent: "reviewer",
      default_agent_source: "project (opencode.json)",
      default_agent_from_project: true }),
    /tighten-only/);
  assert.match(app, /mergedDefaultAgentText\(merged\)/);
  assert.match(app, /scene === "agent-default"/);
  assert.match(checks, /scene=agent-default/);
});

test("picker wiring: Default label, Build opt-out, stale guard", () => {
  assert.match(app, /state\.defaultAgent = \(res && res\.default_agent\)/);
  assert.match(app, /buildOption\.value = "build"/);
  assert.match(app, /opts out of default_agent/);
  assert.match(app, /state\.agent !== "build"/);
  assert.match(app, /ca\.from_default \? " \(default_agent, "/);
});

test("core contract: resolution, trust guard, merged layers", () => {
  assert.match(core, /pub fn resolve_default_agent\(/);
  assert.match(core, /a default agent must be visible/);
  assert.match(core, /cannot auto-apply an agent that may loosen/);
  assert.match(merged, /default_agent_from_project/);
  assert.match(merged, /wins over project config/);
  assert.match(config, /pub default_agent: Option<String>/);
  assert.match(config, /"default_agent",\n    "enable_project_hooks"/);
});

test("shell + CLI contract: same core resolution", () => {
  assert.match(shell, /resolve_default_agent\(/);
  assert.match(shell, /default_agent: default_agent_dto\(&catalog, &merged\)/);
  assert.match(shell, /from_default: bool/);
  assert.match(cli, /resolve_default_agent\(/);
  assert.match(cli, /agent_from_default/);
  assert.match(cli, /default_agent_from_project/);
  assert.match(cli, /fn default_agent_report\(/);
});
