/* Round 129 notify by typing: the turn-complete
 * notification was a Settings checkbox, a test button and a
 * palette toggle only, so typing /notify went to the model
 * as a prompt, and mid-turn there was no typed way to turn
 * it on for the long turn already running. Now
 * /notify [status|on|off|test] reports it bare, on/off are
 * explicit (never a toggle), test is the shared explicit
 * send, and every verb acts immediately mid-turn. Parser
 * and status text exercised for real; wiring is static
 * contract; the DEMO scene exercises the real handlers in
 * check-ui.mjs. UI-only: no core/CLI/shell change (shell
 * still uncompiled on this VM — missing webkit2gtk/gtk).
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
const shots = read("scripts/screenshots.mjs");

const helperSrc = app.slice(app.indexOf("function parseNotifySlash"),
  app.indexOf("/* The one setter, shared by the Settings checkbox"));
const make = new Function(helperSrc +
  "\nreturn { parseNotifySlash, notifyStatusText };");
const n = make();

test("bare/status reports, on/off/test verbs with aliases", () => {
  for (const arg of ["", "   ", null, "status", "STATUS", "show"]) {
    assert.deepEqual(n.parseNotifySlash(arg),
      { action: "status" }, String(arg));
  }
  assert.deepEqual(n.parseNotifySlash("on"), { action: "on" });
  assert.deepEqual(n.parseNotifySlash("enable"), { action: "on" });
  assert.deepEqual(n.parseNotifySlash("off"), { action: "off" });
  assert.deepEqual(n.parseNotifySlash("disable"), { action: "off" });
  assert.deepEqual(n.parseNotifySlash("test"), { action: "test" });
});

test("extra words refuse, changing/sending nothing", () => {
  for (const arg of ["on now", "off please", "test again",
                     "status quo"]) {
    const err = n.parseNotifySlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/notify \[status\|on\|off\|test\|mcp/);
    assert.match(err, /Nothing was changed/);
    assert.match(err, /no notification was sent/);
  }
});

test("unknown verb refuses with usage, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "flip", "yes",
                     "<redacted>"]) {
    const err = n.parseNotifySlash(arg).error;
    assert.match(err, /does not know that verb/);
    assert.match(err, /Usage: \/notify/);
    assert.match(err, /never a toggle/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
    assert.ok(!err.includes("secret"), "verb must not be echoed");
  }
});

test("status text: off is the default, on names the limits", () => {
  const off = n.notifyStatusText(false, { demo: false });
  assert.match(off, /notification is off \(the default\)/);
  assert.match(off, /\/notify on turns it on/);
  assert.match(off, /hidden or unfocused/);
  assert.match(off, /\/notify test/);
  assert.ok(!off.includes("DEMO"));
  const on = n.notifyStatusText(true, { demo: false });
  assert.match(on, /notification is on/);
  assert.match(on, /hidden or unfocused/);
  assert.match(on, /fixed, generic OS notification/);
  assert.match(on, /never leave the app/);
  assert.match(on, /permission pause is not a finish/);
  assert.match(on, /OS can still mute it/);
  assert.match(on, /\/notify off turns it off/);
});

test("status text: DEMO is simulated and persists nothing", () => {
  for (const enabled of [true, false]) {
    const text = n.notifyStatusText(enabled, { demo: true });
    assert.match(text, /DEMO: simulated/);
    assert.match(text, /no OS notification is sent/);
    assert.match(text, /nothing is persisted/);
  }
});

test("one setter/test shared by checkbox, palette and slash", () => {
  assert.match(app, /function setNotifyTurnComplete\(enabled, announceToast\)/);
  assert.match(app, /function sendTestNotification\(\)/);
  assert.match(app, /function runNotifySlash\(rest\)/);
  /* Checkbox and palette go through the setter, not their
   * own state/storage writes. */
  assert.match(app,
    /\$\("notify-turn-complete"\)\.addEventListener\("change", \(e\) => \{\s*setNotifyTurnComplete\(e\.target\.checked, false\);/);
  assert.match(app,
    /setNotifyTurnComplete\(!state\.notifyTurnComplete, true\)/);
  assert.match(app,
    /\$\("test-notification"\)\.addEventListener\("click",\s*\(\) => sendTestNotification\(\)\);/);
  /* Already-that says so instead of toggling; DEMO does
   * not persist the choice. */
  assert.match(app, /notification is already/);
  assert.match(app,
    /if \(!DEMO\) \{\s*storageSet\("boc\.notifyTurnComplete"/);
  /* Only the kind crosses the bridge, as before. */
  assert.match(app, /invoke\("notify_turn_complete", \{ kind \}\)/);
  assert.doesNotMatch(app, /notify_turn_complete", \{[^}]*title/);
});

test("built-ins, palette, Settings, shortcuts, DEMO", () => {
  assert.match(app, /"queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /notify: "Notifications/);
  assert.match(app, /case "notify": \{/);
  assert.match(app, /add\("action", "Turn-complete notification status", "\/notify"/);
  assert.match(app, /add\("action", "Send a test notification", "\/notify test"/);
  assert.match(html,
    /<kbd>\/notify \[status\|on\|off\|test\]<\/kbd>/);
  assert.match(html, /never a toggle, so <kbd>\/notify on<\/kbd> twice/);
  assert.match(html, /\/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "notify-slash"/);
  assert.match(app, /queueSubmit\("\/notify on"\)/);
  assert.match(shots,
    /"attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});

test("mid-turn: queueSubmit runs /notify before the permission refusal", () => {
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.ok(queue.indexOf("notifyMatch") >= 0);
  assert.ok(queue.indexOf("notifyMatch") <
    queue.indexOf("state.pendingPermission"));
  assert.match(queue, /runNotifySlash\(notifyMatch\[2\]/);
  /* A custom Markdown /notify still wins and queues. */
  assert.match(queue,
    /cmd\.name\.toLowerCase\(\) === "notify"/);
});
