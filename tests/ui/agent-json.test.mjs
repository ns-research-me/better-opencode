/* Round 221 JSON-config agents + color + global
 * OpenCode agents dir (OpenCode parity row 2):
 * `"agent"` maps in project opencode.json(c), user
 * config.json and ~/.config/opencode load live
 * (Markdown same-name wins, project tighten-only,
 * user/global may loosen), and `color:` shows as
 * the picker/@menu dot. Core parsing/discovery is
 * Rust-tested; here the colour validation and menu
 * helpers run for real and the shell/CLI wiring is
 * pinned as contract (Tauri shell uncompiled on
 * this VM — webkit2gtk/gtk).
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
const css = read("ui/styles.css");
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const coreAgents = read("crates/core/src/agents.rs");
const coreConfig = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

const slice = (from, to) => app.slice(app.indexOf(from), app.indexOf(to));
const colorSrc = slice("function agentColorCss", "function renderAgentColorDot");
const agentColorCss = new Function(colorSrc + "\nreturn agentColorCss;")();
const mentionableSrc = slice("function builtinOverride", "function selectedCustomAgent") +
  slice("function mentionableAgents", "async function ensureProjectFiles");
const mentionableAgents = new Function("state",
  mentionableSrc + "\nreturn mentionableAgents;");

test("agent colour validates hex and theme names, rejects raw text", () => {
  assert.equal(agentColorCss("#E8B34B"), "#e8b34b");
  assert.equal(agentColorCss("accent"), "var(--accent)");
  assert.equal(agentColorCss("warning"), "var(--amber)");
  assert.equal(agentColorCss("error"), "var(--red)");
  for (const bad of [null, "", "red", "#12345", "#1234567",
    "url(javascript:x)", "expression(x)", "#e8b34b;background:red"]) {
    assert.equal(agentColorCss(bad), null, String(bad));
  }
});

test("@ menu agents carry their colour, plain task has none", () => {
  const state = { customAgents: [
    { name: "scout", kind: "subagent", disabled: false, hidden: false,
      description: "S", color: "info" },
    { name: "docs", kind: "all", disabled: false, hidden: false,
      description: "D", color: "#63b98c" },
  ] };
  const agents = mentionableAgents(state)();
  assert.equal(agents[0].name, "task");
  assert.equal(agents[0].color, null);
  assert.equal(agents.find((a) => a.name === "scout").color, "info");
  assert.equal(agents.find((a) => a.name === "docs").color, "#63b98c");
});

test("DEMO agents show JSON + global sources, labelled", () => {
  const demo = slice("const DEMO_AGENTS", "/* DEMO project context");
  assert.ok(demo.includes('source: "project (opencode.json)"'));
  assert.ok(demo.includes("opencode.json (DEMO)"));
  assert.ok(demo.includes('source: "global (opencode)"'));
  /* Round 298: docs-writer is the frontmatter
   * `name:` ID of explainer.md. */
  assert.ok(demo.includes("~/.config/opencode/agents/explainer.md (DEMO)"));
  assert.ok(demo.includes('color: "#e8b34b"'));
});

test("picker dot + menu dot wiring, near-black preserved", () => {
  assert.ok(html.includes('id="agent-color-dot"'));
  assert.ok(css.includes(".agent-color-dot"));
  assert.ok(app.includes("renderAgentColorDot()"));
  assert.ok(app.includes("agentColorCss(item.color)"));
  // The dot style only ever receives validated CSS.
  assert.ok(!app.includes("style.background = agent.color"));
});

test("core discovery: JSON maps, global dir, precedence, safety", () => {
  for (const needle of [
    "parse_agent_json",
    "load_json_agents",
    "discover_agents_with_global",
    "global_opencode_dir",
    "OPENCODE_CONFIG_DIR",
    "OPENCODE_CONFIG",
    "ProjectConfig",
    "GlobalOpencode",
    "may_loosen",
    "{file:...} reference refused",
    "not substituted",
    "Markdown beats JSON for the same name",
  ]) {
    assert.ok(coreAgents.includes(needle), needle);
  }
  // Project JSON is tighten-only by construction:
  // only User/GlobalOpencode may loosen.
  assert.ok(coreAgents.includes(
    "matches!(self, AgentSource::User | AgentSource::GlobalOpencode)"));
});

test("config preserves agents, inspection shows names only", () => {
  assert.ok(coreConfig.includes("pub agent: BTreeMap<String, Value>"));
  assert.ok(coreConfig.includes("pub agents: BTreeMap<String, Value>"));
  assert.ok(coreConfig.includes('"agent",\n    "agents",'));
  // Round 222 added "formatter", round 227 the
  // provider lists, round 228 "permission", round
  // 231 "command"/"commands", round 232
  // "instructions", round 233 "compaction",
  // round 235 "tool_output", round 237 "tools",
  // round 238 "watcher", round 240
  // "policies"/"experimental", round 260
  // "mcp_timeout", round 265 "skills", round
  // 279 "lsp", round 289 "worktree", round
  // 291 "attachment", round 292 "media", round
  // 294 "permissions", round 296 "mode",
  // round 342 "websearch", to
  // the structured keys (multi-line since);
  // agents stay in it.
  assert.ok(coreConfig.includes(
    'const COMPLEX_CONFIG_KEYS: &[&str] = &[\n    "providers",\n    "mcp",\n    "model_pricing",\n    "agent",\n    "agents",\n    "mode",\n    "command",\n    "commands",\n    "formatter",\n    "disabled_providers",\n    "enabled_providers",\n    "permission",\n    "permissions",\n    "instructions",\n    "skills",\n    "compaction",\n    "tool_output",\n    "tools",\n    "watcher",\n    "policies",\n    "experimental",\n    "mcp_timeout",\n    "lsp",\n    "worktree",\n    "attachment",\n    "media",\n    "websearch",\n];'));
});

test("shell + CLI carry colour and may-loosen, no prompt leak", () => {
  assert.ok(shell.includes("color: a.color.clone()"));
  assert.ok(shell.includes("color: agent.color.clone()"));
  assert.ok(cli.includes('"color": agent.color'));
  assert.ok(cli.includes("agent.source.may_loosen()"));
  assert.ok(!cli.includes("AgentSource::User"));
  assert.ok(checks.includes("agent colour dot painted"));
  assert.ok(checks.includes("json agent source in toast"));
});
