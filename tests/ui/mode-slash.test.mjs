/* Round 135 mode by typing: Plan/Build was the footer
 * buttons, Shift+Tab and a palette toggle only, /plan and
 * /build switch-and-send, and typing /mode went to the
 * model as a billed prompt. Now /mode [status|plan|build|
 * toggle] reports or sets the mode for the next turn:
 * plan/build explicit (never a toggle), toggle the
 * explicit flip. Enforcement stays the backend's; the
 * running turn and already-queued prompts keep their mode.
 * Parser and report text exercised for real; wiring is
 * static contract; the DEMO scene exercises the real
 * handlers in check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM — missing
 * webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseModeSlash"),
  app.indexOf("function runModeSlash"));
const make = new Function(helperSrc +
  "\nreturn { parseModeSlash, modeStatusText };");
const n = make();

test("bare, status and show report the mode in force", () => {
  for (const arg of ["", "   ", null, "status", "STATUS", "show"]) {
    assert.deepEqual(n.parseModeSlash(arg),
      { action: "status" }, String(arg));
  }
});

test("plan and build set explicitly; toggle flips", () => {
  assert.deepEqual(n.parseModeSlash("plan"),
    { action: "set", mode: "plan" });
  assert.deepEqual(n.parseModeSlash(" BUILD "),
    { action: "set", mode: "build" });
  assert.deepEqual(n.parseModeSlash("toggle"), { action: "toggle" });
  assert.deepEqual(n.parseModeSlash("switch"), { action: "toggle" });
});

test("unknown and extra words refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "plan please",
                     "toggle now", "agent", "readonly"]) {
    const err = n.parseModeSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/mode \[status\|plan\|build\|toggle\]/);
    assert.match(err, /Nothing was changed or sent/);
    assert.ok(!err.includes("secret"), "word must not be echoed");
  }
});

test("plan report states read-only backend enforcement", () => {
  const text = n.modeStatusText({ mode: "plan", demo: false });
  assert.match(text, /Mode — Plan \(read-only\)/);
  assert.match(text, /read\/search\/git tools only/);
  assert.match(text, /mutating calls are refused and no MCP tools are offered/);
  assert.match(text, /Enforcement is the backend's, not this label/);
  assert.match(text, /\/mode build switches/);
  assert.ok(!text.includes("DEMO"));
});

test("build report states full toolset, gated", () => {
  const text = n.modeStatusText({ mode: "build" });
  assert.match(text, /Mode — Build: the next turn offers the full toolset/);
  assert.match(text, /gated by permission prompts/);
  assert.match(text, /\/mode plan switches, \/mode toggle flips \(Shift\+Tab too\)/);
});

test("running turn, permission wait and queue keep their mode", () => {
  const running = n.modeStatusText(
    { mode: "plan", turnRunning: true, queued: 2 });
  assert.match(running, /running and keeps the mode it started with/);
  assert.match(running, /2 already-queued prompts keep the mode they were queued under/);
  const waiting = n.modeStatusText(
    { mode: "build", turnRunning: true,
      pendingPermission: true, queued: 1 });
  assert.match(waiting, /permission prompt is waiting/);
  assert.match(waiting, /does not answer it/);
  assert.match(waiting, /1 already-queued prompt keeps the mode it was queued under/);
  assert.ok(!waiting.includes("A turn is running"));
});

test("demo report is labelled simulated", () => {
  const text = n.modeStatusText({ mode: "build", demo: true });
  assert.match(text, /DEMO: simulated mode over mock state/);
  assert.match(text, /nothing was sent to a model/);
});

test("mid-turn path, built-ins, palette, Settings, DEMO", () => {
  /* queueSubmit runs /mode immediately, before the typo
   * guard, and a custom Markdown /mode still wins. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.match(queue, /\/\(mode\)/);
  assert.match(queue, /cmd\.name\.toLowerCase\(\) === "mode"/);
  assert.ok(queue.indexOf('"(mode)"') <
    queue.indexOf("refuseSlashTypo(text)"));
  assert.match(app, /"onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /mode: "Plan\/Build mode/);
  assert.match(app, /case "mode": \{/);
  assert.match(app, /"Mode status \(Plan\/Build\)", "\/mode"/);
  assert.match(app, /Shift\+Tab \\u00b7 \/mode toggle/);
  assert.match(html, /<kbd>\/mode \[status\|plan\|build\|toggle\]<\/kbd>/);
  assert.match(html, /already queued keep the mode they started\/were queued under/);
  assert.match(html, /\/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "mode-slash"/);
  assert.match(shots, /"status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
