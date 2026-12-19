/* Round 231 JSON-config commands + global OpenCode
 * command dirs (OpenCode parity rows 4/5/6):
 * "command"/"commands" maps in project
 * opencode.json(c), user config.json,
 * OPENCODE_CONFIG and ~/.config/opencode load live
 * (Markdown same-name wins, "command" beats
 * "commands"), agent plan/build sets the mode; a
 * custom agent / subtask applies since round 242
 * (see commands-agent.test.mjs).
 * Core parsing/discovery is Rust-tested; here the
 * shell/CLI/UI wiring is pinned as contract
 * (Tauri shell uncompiled on this VM —
 * webkit2gtk/gtk) and the DEMO scene is pinned.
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/commands.rs");
const coreConfig = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

test("core discovery: JSON maps, global dir, precedence, safety", () => {
  assert.match(core, /pub fn parse_command_json\(/);
  assert.match(core, /pub fn discover_commands_with_global\(/);
  assert.match(core, /CommandSource::ProjectConfig/);
  assert.match(core, /CommandSource::GlobalOpencode/);
  assert.match(core, /"commands", "command"/);
  assert.match(core, /global_opencode_dir/);
  assert.match(core, /OPENCODE_CONFIG/);
  /* {env:...} never substituted; {file:...}
   * confined to the config tree. */
  assert.match(core, /not substituted \(left literal\)/);
  assert.match(core, /target\.starts_with\(&base\)/);
  /* Custom agent + subtask parse (round 242). */
  assert.match(core, /pub subtask: Option<bool>/);
});

test("config preserves commands, inspection shows names only", () => {
  assert.ok(coreConfig.includes("pub command: BTreeMap<String, Value>"));
  assert.ok(coreConfig.includes("pub commands: BTreeMap<String, Value>"));
  assert.ok(coreConfig.includes('"command",\n    "commands",'));
  assert.match(coreConfig, /command: config\.command\.keys\(\)/);
});

test("shell + CLI carry agent, no template leak in list DTOs", () => {
  assert.match(shell, /agent: c\.agent\.clone\(\)/);
  assert.match(cli, /"agent": c\.agent/);
  assert.match(cli, /resolve_command_agent/);
});

test("UI lists JSON source + agent, DEMO scene pinned", () => {
  assert.match(app, /agent: " \+ cmd\.agent/);
  assert.match(app, /scene === "commands-json"/);
  assert.match(app, /project \(opencode\.json\) \(DEMO\)/);
  assert.match(html, /<code>"command"<\/code> in <code>opencode\.json\(c\)<\/code>/);
  assert.match(checks, /commands-json scene is DEMO-labelled/);
  assert.match(checks, /json command agent stated/);
});
