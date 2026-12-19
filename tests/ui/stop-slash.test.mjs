/* Round 103 stop by typing: stopping a turn was the Stop button,
 * Esc or the palette only, so typing /stop sent it to the model —
 * and had it been a built-in it would have been refused by the
 * queue path ("wait for this turn"), the one answer that makes no
 * sense for stop. /stop now joins BUILTIN_SLASH and queueSubmit
 * runs exact /stop immediately mid-turn (before the permission
 * refusal, since stopTurn closes that prompt with its turn),
 * while every other built-in still refuses to queue. Static
 * contract checks (the Tauri shell cannot compile on the dev VM —
 * missing webkit2gtk/gtk); the DEMO scene exercises the real
 * queueSubmit -> runBuiltinSlash -> stopTurn path in check-ui.mjs.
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
const shots = read("scripts/screenshots.mjs");

const queue = app.slice(app.indexOf("function queueSubmit(text) {"),
  app.indexOf("function holdQueue("));
const slash = app.slice(app.indexOf('case "stop": {'),
  app.indexOf('case "compact":'));

test("built-in with autocomplete info; custom commands keep precedence", () => {
  assert.match(app, /"pin", "unpin", "archive", "unarchive", "delete", "stop",\s*"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\];/);
  assert.match(app, /stop: "Stop the running turn/);
  /* Precedence in both paths: runBuiltinSlash and queueSubmit. */
  assert.match(app, /state\.customCommands\.some\(\(cmd\) => cmd\.name\.toLowerCase\(\) === name\)/);
  assert.match(queue, /cmd\.name\.toLowerCase\(\) === "stop"/);
});

test("queueSubmit runs exact /stop immediately, before permission refusal", () => {
  assert.match(queue, /const stopMatch = \/\^\\\/\(stop\)/);
  assert.ok(queue.indexOf("stopMatch") <
    queue.indexOf("if (state.pendingPermission)"));
  assert.match(queue, /"\/stop status" : "\/stop"/);
  /* Composer cleared + history recorded like a normal submit,
   * never queued. */
  assert.match(queue, /recordPromptHistory\(text\);\s*input\.value = "";/);
  const stopBranch = queue.slice(queue.indexOf("const stopMatch"),
    queue.indexOf("if (state.pendingPermission)"));
  assert.doesNotMatch(stopBranch, /queuePrompt\(/);
});

test("/stop bad word refuses in both paths, text kept mid-turn", () => {
  /* Round 182: status/report joins bare on the
   * immediate path; any other word refuses
   * unrepeated via the shared parser. */
  assert.match(queue, /parseStopSlash\(stopMatch\[2\]/);
  assert.match(queue, /Your text stays in the composer/);
  assert.match(slash, /runStopSlash\(rest\)/);
  assert.doesNotMatch(slash, /invoke\(/);
});

test("other built-ins still refuse to queue", () => {
  assert.match(queue, /is a local action and does not/);
  assert.match(queue, /BUILTIN_SLASH\.includes\(slash\[1\]\.toLowerCase\(\)\)/);
  /* The stop exception is exact-name only, not a prefix. */
  assert.doesNotMatch(queue, /startsWith\("\/stop"\)/);
});

test("slash case shares stopTurn; already-stopping and !shell named", () => {
  /* Round 182: the shared runner owns those guards. */
  assert.match(app, /function runStopSlash\(rest\)/);
  assert.match(app, /state\.stopRequested/);
  assert.match(app, /A stop is already on its way/);
  assert.match(app, /!state\.turnInFlight && state\.sending/);
  assert.match(app, /no backend stop/);
  /* Idle /stop reaches stopTurn's own nothing-to-stop toast. */
  assert.match(app, /No turn is running — nothing to stop/);
});

test("stopTurn semantics unchanged: permission closes, queue held", () => {
  const stop = app.slice(app.indexOf("async function stopTurn() {"),
    app.indexOf("// ---------------------------------------------------------------- prompt queue"));
  assert.match(stop, /closeModal\("permission-modal"/);
  assert.match(stop, /invoke\("stop_turn", \{\}\)/);
  assert.match(stop, /holdQueue\("you stopped this turn \(DEMO simulated\)\."\)/);
});

test("palette label localised EN/AR with Esc + /stop hint", () => {
  assert.match(app, /add\("action", t\("stopCurrentTurn"\), "Esc \\u00b7 \/stop",\s*\(\) => runBuiltinSlash\("\/stop"\)\)/);
  assert.match(i18n, /stopCurrentTurn: "Stop current turn"/);
  assert.match(i18n, /stopCurrentTurn: "إيقاف الدور الحالي"/);
  /* Palette action only offered while a turn is in flight. */
  const palette = app.slice(app.indexOf("function paletteCommands() {"),
    app.indexOf("function paletteScore("));
  assert.ok(palette.indexOf("if (state.turnInFlight)") <
    palette.indexOf('t("stopCurrentTurn")'));
});

test("mid-turn hint + Settings document it; DEMO scene staged", () => {
  assert.match(app, /Esc, Stop or \/stop ends this turn/);
  assert.match(html, /<kbd>\/stop<\/kbd>/);
  assert.match(html, /acts immediately mid-turn instead of refusing to queue/);
  assert.match(html, /\/pin \/unpin \/archive \/unarchive \/delete \/stop \/permissions \/tasks \/todos \/search \/sidebar \/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "stop-slash"/);
  assert.match(app, /queueSubmit\(input\.value\)/);
  assert.match(shots, /"delete-slash",\s*"stop-slash",/);
});
