/* Round 90 stop-a-turn: a running turn used to be unstoppable —
 * the composer locked, no Stop button existed, Esc only closed
 * panels, and the only bound was the step cap. Now core has a
 * CancelToken, the shell a stop_turn command, the CLI Ctrl+C,
 * and the UI a Stop button + Esc (last in the hierarchy) + a
 * Stop-turn button inside the permission modal. Static contract
 * checks (the Tauri shell cannot compile on the dev VM — missing
 * webkit2gtk/gtk); the DEMO scene exercises the staged in-flight
 * state in scripts/check-ui.mjs, and the real CLI stop is
 * asserted by scripts/screenshot-chat-stop-turn.mjs.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const html = read("ui/index.html");
const app = read("ui/app.js");
const i18n = read("ui/i18n.js");
const shell = read("src-tauri/src/main.rs");
const core = read("crates/core/src/agent.rs");

test("Stop button beside Send, shown only while a turn runs", () => {
  assert.match(html, /id="stop-btn" class="btn btn-danger" hidden/);
  assert.ok(html.indexOf('id="stop-btn"') < html.indexOf('id="send-btn"'));
  assert.match(i18n, /stop: "Stop"/);
  assert.match(i18n, /stop: "إيقاف"/);
  assert.match(app, /function refreshStopButton/);
  /* Exactly while in flight and no stop already on its way —
   * !shell (sending, not turnInFlight) gets no Stop button. */
  assert.match(app, /btn\.hidden = !\(state\.turnInFlight && !state\.stopRequested\)/);
  assert.match(app, /\$\("stop-btn"\)\.addEventListener\("click", \(\) => stopTurn\(\)\)/);
  /* Settings documents the gesture and its honest limits. */
  assert.match(html, /then stop the running turn/);
  assert.match(html, /completed tool effects are not rolled back/);
});

test("cancelled is terminal, not an error; Esc stops last", () => {
  assert.match(core, /Cancelled,/);
  assert.match(core, /AgentEvent::Cancelled\.is_terminal|Cancelled\n {8}\)/);
  assert.match(app, /case "cancelled":/);
  assert.match(app, /state\.turnStopped = true/);
  assert.match(app, /Stopped by user\. Your prompt is saved/);
  /* Running cards flip to stopped; no failure notification. */
  assert.match(app, /status: "stopped"/);
  assert.match(app, /if \(!state\.turnStopped\) \{\n {8}maybeNotifyTurnComplete/);
  /* Esc hierarchy: dialog/diff/terminal first, then stop; a
   * permission prompt still blocks Esc, so the modal carries
   * its own Stop-turn button. */
  const esc = app.slice(app.indexOf('if (e.key === "Escape") {\n      // Permission modal'));
  assert.ok(esc.indexOf("closeModal(top)") < esc.indexOf("stopTurn()"));
  assert.ok(esc.indexOf('setTerminalOpen(false)') < esc.indexOf("stopTurn()"));
  assert.match(html, /id="perm-stop"/);
  assert.match(app, /\$\("perm-stop"\)\.addEventListener\("click", \(\) => stopTurn\(\)\)/);
  /* stopTurn closes a waiting permission modal and never tears
   * down locally on a refused/unknown stop. */
  assert.match(app, /closeModal\("permission-modal", \{ restore: false \}\)/);
  assert.match(app, /the turn is still running/);
});

test("shell stop_turn pulls the installed token and clears prompts", () => {
  assert.match(shell, /fn stop_turn/);
  assert.match(shell, /current_cancel: Mutex<Option<CancelToken>>/);
  assert.match(shell, /token\.cancel\(\)/);
  assert.match(shell, /pending_permissions\)\.clear\(\)/);
  /* Installed before the turn stores anything, cleared on every
   * return path, shared with subagent children. */
  assert.match(shell, /let _cancel_guard = CancelGuard\(state\)/);
  assert.equal((shell.match(/with_cancel_token\(cancel_token\.clone\(\)\)/g) || []).length, 2);
  assert.match(shell, /stop_turn,\n/);
  /* DEMO scene + mock are labelled simulated. */
  assert.match(app, /scene === "stop"/);
  assert.match(app, /simulated in-flight turn, no model is running/);
  assert.match(app, /case "stop_turn":/);
});
