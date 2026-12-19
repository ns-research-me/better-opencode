/* Round 130 tray by typing: close-to-tray was a Settings
 * checkbox only, so typing /tray went to the model as a
 * prompt. Now /tray [status|on|off] reports the shell's
 * actual preference and tray availability bare, on/off are
 * explicit (never a toggle), and every verb acts
 * immediately mid-turn. Parser and status text exercised
 * for real; wiring is static contract; the DEMO scene
 * exercises the real handlers in check-ui.mjs. UI-only:
 * no core/CLI/shell change (shell still uncompiled on
 * this VM — missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseTraySlash"),
  app.indexOf("/* Fetch the shell's desktop prefs"));
const make = new Function(helperSrc +
  "\nreturn { parseTraySlash, trayStatusText };");
const n = make();

test("bare/status reports, on/off verbs with aliases", () => {
  for (const arg of ["", "   ", null, "status", "STATUS", "show"]) {
    assert.deepEqual(n.parseTraySlash(arg),
      { action: "status" }, String(arg));
  }
  assert.deepEqual(n.parseTraySlash("on"), { action: "on" });
  assert.deepEqual(n.parseTraySlash("enable"), { action: "on" });
  assert.deepEqual(n.parseTraySlash("off"), { action: "off" });
  assert.deepEqual(n.parseTraySlash("disable"), { action: "off" });
});

test("extra words refuse, changing nothing", () => {
  for (const arg of ["on now", "off please", "status quo"]) {
    const err = n.parseTraySlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/tray \[status\|on\|off\]/);
    assert.match(err, /Nothing was changed/);
  }
});

test("unknown verb refuses with usage, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "flip", "yes",
                     "test", "<redacted>"]) {
    const err = n.parseTraySlash(arg).error;
    assert.match(err, /does not know that verb/);
    assert.match(err, /Usage: \/tray/);
    assert.match(err, /never a toggle/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
    assert.ok(!err.includes("secret"), "verb must not be echoed");
  }
});

test("status text: off is the default, tray presence named", () => {
  const offTray = n.trayStatusText(
    { close_to_tray: false, tray_available: true },
    { demo: false });
  assert.match(offTray, /Close-to-tray is off \(the default\)/);
  assert.match(offTray, /closing the window quits/);
  assert.match(offTray, /tray icon is present/);
  assert.match(offTray, /\/tray on/);
  assert.ok(!offTray.includes("DEMO"));
  const offNoTray = n.trayStatusText(
    { close_to_tray: false, tray_available: false },
    { demo: false });
  assert.match(offNoTray, /no tray icon could be created/);
  assert.match(offNoTray, /closing would still quit/);
});

test("status text: on hides only while a tray icon exists", () => {
  const onTray = n.trayStatusText(
    { close_to_tray: true, tray_available: true },
    { demo: false });
  assert.match(onTray, /Close-to-tray is on/);
  assert.match(onTray, /hides it to the tray/);
  assert.match(onTray, /Quit lives in the tray menu/);
  const onNoTray = n.trayStatusText(
    { close_to_tray: true, tray_available: false },
    { demo: false });
  assert.match(onNoTray, /Close-to-tray is on, but no tray icon/);
  assert.match(onNoTray, /closing the window still quits/);
  assert.match(onNoTray, /never hidden with no way back/);
  assert.match(onNoTray, /preference is saved/);
});

test("status text: DEMO is simulated and persists nothing", () => {
  for (const enabled of [true, false]) {
    const text = n.trayStatusText(
      { close_to_tray: enabled, tray_available: false },
      { demo: true });
    assert.match(text, /DEMO: simulated/);
    assert.match(text, /no tray icon in a browser tab/);
    assert.match(text, /nothing is persisted/);
  }
});

test("one setter shared by checkbox, palette and slash", () => {
  assert.match(app, /async function setCloseToTray\(enabled, announceToast\)/);
  assert.match(app, /async function runTraySlash\(rest\)/);
  assert.match(app,
    /\$\("close-to-tray"\)\.addEventListener\("change", \(e\) => \{\s*setCloseToTray\(e\.target\.checked, true\);/);
  assert.match(app, /setCloseToTray\(!prefs\.close_to_tray, true\)/);
  /* Already-that reads the shell first and writes nothing;
   * a failed save restores the checkbox to reality. */
  assert.match(app, /current = await loadDesktopPrefs\(\)/);
  assert.match(app, /Close-to-tray is already/);
  assert.match(app, /renderDesktopPrefs\(current\)/);
  assert.match(app, /invoke\("set_close_to_tray",\s*\{ enabled: want \}\)/);
  /* Palette never claims an unread state. */
  assert.match(app, /state\.closeToTray === null/);
  assert.match(app, /"Close-to-tray: toggle"/);
});

test("built-ins, palette, Settings, shortcuts, DEMO, mid-turn", () => {
  assert.match(app, /"history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /tray: "Close-to-tray/);
  assert.match(app, /case "tray": \{/);
  assert.match(app, /add\("action", "Close-to-tray status", "\/tray"/);
  assert.match(html,
    /<kbd>\/tray \[status\|on\|off\]<\/kbd>/);
  assert.match(html, /never a toggle, so <kbd>\/tray on<\/kbd> twice/);
  assert.match(html, /\/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "tray-slash"/);
  assert.match(app, /queueSubmit\("\/tray on"\)/);
  assert.match(shots,
    /"history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.ok(queue.indexOf("trayMatch") >= 0);
  assert.ok(queue.indexOf("trayMatch") <
    queue.indexOf("state.pendingPermission"));
  assert.match(queue, /runTraySlash\(trayMatch\[2\]/);
  /* A custom Markdown /tray still wins and queues. */
  assert.match(queue,
    /cmd\.name\.toLowerCase\(\) === "tray"/);
});
