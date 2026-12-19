/* Round 371/381/382/389 custom tools: trust-gated code-defined tools.
 * Static contract checks (shell uncompiled on this VM):
 * core discovery/trust, CLI list/show/check + chat flags,
 * desktop registry + Settings toggle, DEMO mock labelled,
 * permission ask default, no JS evaluation anywhere. */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const core = read("crates/core/src/custom_tools.rs");
const cli = read("crates/cli/src/main.rs");
const shell = read("src-tauri/src/main.rs");
const app = read("ui/app.js");
const html = read("ui/index.html");
const completions = read("crates/core/src/completions.rs");

test("core: project tools opt-in only, trusted win, JS never executed", () => {
  assert.match(core, /ENABLE_PROJECT_TOOLS_ENV/);
  assert.match(core, /project custom tools are disabled until you enable them/);
  assert.match(core, /TypeScript\/JavaScript tool definitions are not executed/);
  assert.match(core, /collides with a built-in/);
  assert.match(core, /env_clear\(\)/);
  assert.match(core, /secret-shaped/);
  assert.match(core, /never a shell string/);
  assert.match(core, /fn read_only\(&self\) -> bool \{\s*false/);
});

test("CLI: boc tools list/show/check and chat flags", () => {
  assert.match(cli, /fn tools_command/);
  assert.match(cli, /spawns nothing|nothing executed/);
  assert.match(cli, /--enable-project-tools/);
  assert.match(cli, /--no-custom-tools/);
  assert.match(cli, /custom_tools\.register_into\(&mut registry\)/);
  assert.match(completions, /"tools"/);
});

test("desktop: registry, DTO, toggle command", () => {
  assert.match(shell, /custom_tools\.register_into\(&mut registry\)/);
  assert.match(shell, /fn set_project_tools_enabled/);
  assert.match(shell, /project_tools_enabled: project_tools_on/);
  assert.match(html, /id="project-tools-enabled"/);
  assert.match(app, /set_project_tools_enabled/);
  assert.match(app, /custom tool: /);
});

test("DEMO: mock listing labelled, toggle simulated", () => {
  assert.match(app, /custom_tools: \[/);
  assert.match(app, /project-tools toggle simulated/);
  assert.match(app, /no custom tool runs here/);
});

test("round 381 multi-tool manifests: composed names, atomic refusal, export context", () => {
  assert.match(core, /MAX_TOOLS_PER_MANIFEST/);
  assert.match(core, /only top-level key in a multi-tool manifest/);
  assert.match(core, /no tool from this file loads/);
  assert.match(core, /BOC_CUSTOM_TOOL_EXPORT/);
  assert.match(core, /context\["export"\]/);
  assert.match(cli, /"export": tool\.export/);
  assert.match(cli, /multi-tool manifest; the script sees it as context\.export/);
  assert.match(app, /math_add/);
  assert.match(app, /math_multiply/);
  assert.match(app, /export " \+ tool\.export \+ " \(multi-tool manifest\)/);
});

test("round 382 invocation context: session/message/call/agent/abort, safely", () => {
  const tools = read("crates/core/src/tools.rs");
  const agent = read("crates/core/src/agent.rs");
  const types = read("crates/core/src/types.rs");
  const share = read("crates/core/src/share.rs");
  assert.match(core, /run_custom_tool_with_context/);
  assert.match(core, /"sessionID": session_id/);
  assert.match(core, /"messageID": message_id/);
  assert.match(core, /"callID": call_id/);
  assert.match(core, /"agent": agent/);
  assert.match(core, /host-kills-process/);
  assert.match(core, /cancelled before it started; nothing was spawned/);
  assert.match(core, /BOC_CUSTOM_TOOL_SESSION_ID/);
  assert.match(core, /BOC_CUSTOM_TOOL_MESSAGE_ID/);
  assert.match(core, /safe_context_value/);
  assert.match(tools, /struct ToolInvocationContext/);
  assert.match(tools, /execute_call_in_message/);
  assert.match(agent, /with_session_id/);
  assert.match(agent, /with_agent_name/);
  assert.match(agent, /ensure_id\(\)/);
  assert.match(types, /valid_message_id/);
  assert.match(cli, /with_session_id\(session\.id\.clone\(\)\)/);
  assert.match(cli, /chat\.no_save/);
  assert.match(cli, /context: directory\/worktree\/sessionID\/messageID\/callID\/agent\/abort/);
  assert.match(shell, /with_session_id\(session_id\.clone\(\)\)/);
  assert.match(app, /context directory\/worktree\/sessionID\/messageID\/callID\/agent\/abort/);
  // Message IDs never ride a share.
  assert.match(share, /message\.id = None/);
  assert.match(share, /share payload carries a message ID/);
});

test("round 389 worktree context: distinct root, honest null, no git spawn", () => {
  assert.match(core, /fn context_worktree/);
  assert.match(core, /"worktree": worktree_display/);
  assert.match(core, /BOC_CUSTOM_TOOL_WORKTREE/);
  assert.match(core, /git is never spawned/);
  assert.match(core, /malformed marker stops the walk/);
  assert.match(core, /env_remove\(var\)/);
  assert.match(cli, /"worktree": "git worktree root containing directory, or null/);
  assert.match(cli, /directory\/worktree\//);
  const docs = read("docs/CUSTOM-TOOLS.md");
  assert.match(docs, /`worktree` — the root of the git worktree/);
  assert.match(docs, /BOC_CUSTOM_TOOL_WORKTREE/);
});
