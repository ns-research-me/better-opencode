/* Round 145 thinking by typing: reasoning blocks were
 * toggle-only (/thinking show refused, and asking which
 * state was in force meant flipping it and flipping back).
 * Now /thinking [show|hide|status] — bare still toggles,
 * show/hide explicit, status only reports, every verb acts
 * immediately mid-turn. Parser and status text exercised
 * for real; wiring is static contract; the DEMO scene
 * exercises the real handlers in check-ui.mjs. UI-only, no
 * core/CLI/shell change; the shell remains uncompiled on
 * this VM (missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseThinkingSlash"),
  app.indexOf("/* The one setter, shared by the palette toggle"));
const make = new Function(helperSrc +
  "\nreturn { parseThinkingSlash, thinkingStatusText };");
const n = make();

test("bare toggles; show/hide/status are explicit", () => {
  assert.deepEqual(n.parseThinkingSlash(""), { action: "toggle" });
  assert.deepEqual(n.parseThinkingSlash("toggle"),
    { action: "toggle" });
  for (const arg of ["show", "on", "expand", "open", "SHOW"]) {
    assert.deepEqual(n.parseThinkingSlash(arg),
      { action: "show" }, arg);
  }
  for (const arg of ["hide", "off", "collapse", "close"]) {
    assert.deepEqual(n.parseThinkingSlash(arg),
      { action: "hide" }, arg);
  }
  for (const arg of ["status", "report", "check"]) {
    assert.deepEqual(n.parseThinkingSlash(arg),
      { action: "status" }, arg);
  }
});

test("unknown and extra words refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "show please",
      "hide now", "status quo", "--yes", "2"]) {
    const err = n.parseThinkingSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/thinking \[show\|hide\|status\]/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes("secret"), "words must not be echoed");
    assert.ok(!err.includes("frobnicate"),
      "words must not be echoed");
  }
});

test("status text: state, count, display-only scope", () => {
  const shown = n.thinkingStatusText(
    { shown: true, count: 2, demo: false });
  assert.match(shown, /^Thinking is shown/);
  assert.match(shown, /2 reasoning block\(s\) rendered/);
  assert.match(shown, /\/thinking hide hides them/);
  assert.match(shown, /still stored with the session/);
  assert.match(shown, /never sent back to the provider/);
  assert.ok(!shown.includes("DEMO"));
  const hidden = n.thinkingStatusText(
    { shown: false, count: 0, demo: true });
  assert.match(hidden, /^Thinking is hidden/);
  assert.match(hidden, /0 reasoning block\(s\) rendered/);
  assert.match(hidden, /\/thinking show shows them/);
  assert.match(hidden, /DEMO: mock reasoning, nothing persists/);
});

test("one setter; already-that changes nothing; DEMO stores nothing", () => {
  const fn = app.slice(app.indexOf("function setThinkingVisibility"),
    app.indexOf("/* /copy (round 93)"));
  assert.match(fn, /if \(!DEMO\) \{\s*\n\s*storageSet\("boc\.showThinking"/);
  assert.match(fn, /applyThinkingVisibility\(\)/);
  assert.match(fn, /function toggleThinking\(\) \{\s*\n\s*setThinkingVisibility\(!state\.showThinking, true\);/);
  /* Explicit show/hide never toggle: already-that says so
   * before any setter call. */
  assert.ok(fn.indexOf("already ") <
    fn.lastIndexOf("setThinkingVisibility(show, true)"));
  assert.match(fn, /#messages \.thinking-block/);
});

test("every verb acts immediately mid-turn, custom wins", () => {
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.match(queue, /thinkingMatch/);
  assert.match(queue,
    /cmd\.name\.toLowerCase\(\) === "thinking"/);
  assert.match(queue, /runThinkingSlash\(thinkingMatch\[2\] \|\| ""\)/);
  /* Before the permission refusal and the generic
   * does-not-queue refusal, like /jump. */
  assert.ok(queue.indexOf("thinkingMatch") <
    queue.indexOf("Answer the permission prompt first"));
  assert.ok(queue.indexOf("thinkingMatch") <
    queue.indexOf("is a local action and does not"));
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "thinking": \{/);
  assert.match(app, /runThinkingSlash\(rest\);/);
  assert.ok(!app.includes("/thinking takes no arguments"));
  assert.match(app,
    /thinking: "Reasoning blocks \\u2014 bare toggles; show, hide or status/);
  assert.match(app, /"Thinking status \(reasoning blocks\)",\s*"\s*\/thinking status"/);
  assert.match(html,
    /<kbd>\/thinking \[show\|hide\|status\]<\/kbd>/);
  assert.match(html, /never a toggle/);
  assert.match(html, /immediately mid-turn/);
  assert.match(app, /scene === "thinking-slash"/);
  assert.match(shots, /"compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
