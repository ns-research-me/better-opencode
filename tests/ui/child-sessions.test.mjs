/* Round 246 child-session storage + navigation
 * (OpenCode parity row 3): every subagent run in a
 * saved turn stores as a real child session under
 * its parent; desktop bar navigates parent ->
 * children -> siblings -> parent (Alt+Shift+arrows,
 * palette), children inspect-only with fork-to-
 * continue; CLI `boc sessions children`. Core/CLI
 * behaviour is Rust-tested; here the DEMO data and
 * wiring contracts are pinned (Tauri shell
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
const html = read("ui/index.html");
const i18n = read("ui/i18n.js");
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const coreSessions = read("crates/core/src/sessions.rs");
const coreSubagent = read("crates/core/src/subagent.rs");
const checks = read("scripts/check-ui.mjs");

test("DEMO children mirror the real shape, labelled simulated", () => {
  assert.match(app, /childSessions: \{/);
  assert.match(app, /parent_session_id: "demo-1", agent_name: "explore"/);
  assert.match(app, /parent_session_id: "demo-1", agent_name: "scout"/);
  assert.match(app, /case "list_child_sessions":/);
  assert.match(app, /Simulated subagent — no prompt ran/);
  assert.match(app, /scene === "child-sessions"/);
  assert.match(checks, /child bar title/);
});

test("navigation bar, keys, palette, inspect-only guard", () => {
  assert.match(html, /id="child-session-bar"/);
  assert.match(app, /function renderChildSessionBar/);
  assert.match(app, /function cycleChildSession/);
  assert.match(app, /function childSessionNav/);
  assert.match(app, /Alt\+Shift\+arrows navigate child/);
  assert.match(app, /knownChildSessions\.get\(state\.activeSessionId\)/);
  assert.match(app, /child sessions are inspect-only/);
  assert.match(app, /forkSession\(active\)/);
  assert.match(i18n, /childSessionsTitle/);
  assert.match(i18n, /جلسات الوكلاء الفرعيين/);
  /* Round 427: the chord is documented in Settings shortcuts
     (it was implemented + palette-labelled but missing there),
     and F3 find-stepping is named in the Ctrl+F entry. */
  assert.match(html, /Alt\+Shift\+↓ \/ ↑ \/ ← \/ →/);
  assert.match(html, /F3 \/ Shift\+F3/);
});

test("core contract: depth-one children out of top-level surfaces", () => {
  assert.match(coreSessions, /create_child_session/);
  assert.match(coreSessions, /children cannot have children/);
  assert.match(coreSessions, /WHERE parent_session_id IS NULL/);
  assert.match(coreSessions, /pub fn list_children/);
  assert.match(coreSessions, /pub fn list_all/);
  assert.match(coreSubagent, /with_child_session_cell/);
  assert.match(coreSubagent, /\[child session: \{id\}\]/);
  assert.match(coreSubagent, /system prompt\s*\n\/\/! is never stored|never stored/);
});

test("CLI/shell contract: children verb, cell wiring, child refusal", () => {
  assert.match(cli, /parse_children_args/);
  assert.match(cli, /boc sessions children <id>/);
  assert.match(cli, /with_child_session_cell\(child_session_cell\.clone\(\)\)/);
  assert.match(cli, /subagent child session of/);
  assert.match(shell, /fn list_child_sessions/);
  assert.match(shell, /list_child_sessions,/);
  assert.match(shell, /with_child_session_cell\(child_session_cell\)/);
  assert.match(shell, /subagent child session \(@\{\}\)/);
});
