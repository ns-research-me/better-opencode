/* Round 15 desktop integration: voice-input stub honesty,
 * turn-complete notification policy, tray shell wiring.
 * Static checks in the style of i18n.test.mjs — the Tauri shell
 * cannot compile on the dev VM (no webkit2gtk/gtk dev libraries),
 * so these pin the contract between ui/, src-tauri/ and core
 * config until a real build exercises it.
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
const shell = read("src-tauri/src/main.rs");
const shellCargo = read("src-tauri/Cargo.toml");
const capability = JSON.parse(read("src-tauri/capabilities/default.json"));
const coreConfig = read("crates/core/src/config.rs");

test("voice input is an honest stub: labelled, no mic APIs anywhere", () => {
  assert.match(html, /id="voice-input"[^>]*data-i18n="voiceInput"/);
  assert.match(html, /Voice \(stub\)/);
  assert.match(html, /Voice input is a stub/);
  assert.match(app, /function voiceStubNotice\(\)/);
  /* The stub must never quietly become a recorder: no microphone,
   * speech-recognition or media-capture API may appear in the UI. */
  for (const api of ["getUserMedia", "SpeechRecognition", "MediaRecorder",
                     "webkitSpeechRecognition"]) {
    assert.ok(!app.includes(api), `app.js must not use ${api} yet`);
    assert.ok(!html.includes(api), `index.html must not use ${api} yet`);
  }
});

test("notification: opt-in, default off, unfocused only, kind only", () => {
  /* Default off: only an explicit "1" enables it. */
  assert.match(app, /notifyTurnComplete: storageGet\("boc\.notifyTurnComplete"\) === "1"/);
  /* Fires only while hidden/unfocused. */
  assert.match(app, /if \(!document\.hidden && document\.hasFocus\(\)\) return;/);
  /* Only the kind crosses the bridge — no title/body/text args. */
  assert.match(app, /invoke\("notify_turn_complete", \{ kind \}\)/);
  assert.doesNotMatch(app, /notify_turn_complete", \{[^}]*title/);
  /* A permission pause is not a finish. */
  assert.match(app, /if \(!state\.pendingPermission\) \{\s*\n\s*\/\* A permission pause/);
  /* DEMO simulates and labels itself. */
  assert.match(app, /case "notify_turn_complete":/);
  assert.match(app, /DEMO: notification simulated/);
  assert.match(html, /id="notify-turn-complete"/);
  assert.match(html, /id="test-notification"/);
});

test("shell notification: plugin wired, fixed generic copy, kind checked", () => {
  assert.match(shellCargo, /tauri-plugin-notification = "2"/);
  assert.match(shell, /\.plugin\(tauri_plugin_notification::init\(\)\)/);
  assert.match(shell, /app\.notification\(\)\s*\n\s*\.builder\(\)/);
  assert.match(shell, /"complete" => Some\(\("Turn complete"/);
  assert.match(shell, /unknown notification kind/);
  assert.match(shell, /notify_turn_complete,/); // in generate_handler!
  /* The UI gets no notification-plugin JS permissions: Rust only. */
  assert.ok(!capability.permissions.some((p) => p.startsWith("notification:")),
    "capability must not grant notification JS permissions");
});

test("tray shell: icon, menu actions, click toggle, quit", () => {
  assert.match(shellCargo, /features = \["tray-icon"\]/);
  assert.match(shell, /TrayIconBuilder::with_id\("main-tray"\)/);
  for (const id of ["tray-show", "tray-hide", "tray-new-session",
                    "tray-settings", "tray-quit"]) {
    assert.ok(shell.includes(`"${id}"`), `tray menu missing ${id}`);
  }
  assert.match(shell, /app\.emit\("tray:\/\/action", "new-session"\)/);
  assert.match(shell, /app\.emit\("tray:\/\/action", "settings"\)/);
  assert.match(shell, /"tray-quit" => app\.exit\(0\)/);
  assert.match(shell, /TrayIconEvent::Click/);
  /* UI listens and guards new-session mid-turn. */
  assert.match(app, /tauriListen\("tray:\/\/action"/);
});

test("close-to-tray: opt-in persisted, never hides without a tray", () => {
  assert.match(coreConfig, /pub close_to_tray: bool/);
  assert.match(shell, /fn should_hide_on_close\(close_to_tray: bool, tray_available: bool\)/);
  assert.match(shell, /close_to_tray && tray_available/);
  assert.match(shell, /WindowEvent::CloseRequested/);
  assert.match(shell, /api\.prevent_close\(\)/);
  assert.match(shell, /fn set_close_to_tray\(/);
  assert.match(shell, /next\.close_to_tray = enabled/);
  assert.match(html, /id="close-to-tray"/);
  /* DEMO: simulated, tray_available false, labelled. */
  assert.match(app, /case "get_desktop_prefs":/);
  assert.match(app, /tray_available: false, simulated: true/);
});
