/* Round 104 strict slash arguments, emptied round 121: the
 * older no-argument built-ins silently ignored whatever
 * followed them — /undo typo undid the edit anyway, /new
 * draft words started a session and dropped the words.
 * Rounds 110-121 gave every one a validated argument
 * (/settings a section, /model a name, /export a format,
 * /new a title, /resume a title/id, /mcp a filter, /diff a
 * file, /terminal show/hide/new/clear/<tab>, /help a
 * filter, /undo /redo a count/all/status), so the
 * NO_ARG_SLASH guard is gone — but an unknown argument
 * still refuses in each command's own parser, unrepeated,
 * before anything runs. Static contract checks (the Tauri
 * shell cannot compile on the dev VM — missing
 * webkit2gtk/gtk); the DEMO scene exercises the real
 * runBuiltinSlash path in check-ui.mjs.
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

const slashFn = app.slice(app.indexOf("function runBuiltinSlash(text) {"),
  app.indexOf("// ---------------------------------------------------------------- command palette"));

test("the round-104 guard is gone; every built-in validates", () => {
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
  assert.match(slashFn, /Round 104's no-argument guard is gone/);
  for (const name of ["undo", "redo", "new", "clear", "sessions",
      "resume", "diff", "terminal", "settings", "mcp", "export",
      "help", "models", "model"]) {
    assert.match(app, new RegExp("\"" + name + "\""),
      name + " missing from BUILTIN_SLASH");
  }
});

test("custom-command precedence still runs before handlers", () => {
  const customAt = slashFn.indexOf("state.customCommands.some");
  const switchAt = slashFn.indexOf("switch (name)");
  assert.ok(customAt >= 0 && customAt < switchAt);
});

test("unknown undo/redo arguments refuse unrepeated", () => {
  const parser = app.slice(app.indexOf("function parseUndoSlash"),
    app.indexOf("function undoStatusText"));
  assert.match(parser, /does not know that argument/);
  assert.match(parser, /not " \+\s*"repeated here, in case it was a key/);
  assert.match(parser, /Nothing was done/);
  assert.match(parser, /recalls your text/);
});

test("argument-taking built-ins keep their own handling", () => {
  assert.match(slashFn, /case "plan": case "build":/);
  assert.match(slashFn, /runPlanBuildSlash\(name, rest\);/); /* round 181 */
  assert.match(slashFn, /runFindSlash\(rest\);/);
  assert.match(slashFn, /runNewSlash\(rest\)/); /* round 175 */
  assert.match(slashFn, /runModelSlash\(rest\)/);
  assert.match(slashFn, /runHelpSlash\(rest\)/);
});

test("exact commands still reach their handlers", () => {
  assert.match(slashFn, /case "new": case "clear":/);
  assert.match(slashFn, /case "undo": case "redo": \{/);
  assert.match(slashFn, /runUndoSlash\(name === "redo", rest\)/);
  assert.match(slashFn, /case "export": \{/);
  assert.match(slashFn, /case "help": \{/);
  /* Palette entries run the exact no-argument form. */
  assert.match(app, /runBuiltinSlash\("\/" \+ name\)/);
});

test("mid-turn queue refusal unchanged (only /stop acts)", () => {
  const queue = app.slice(app.indexOf("function queueSubmit(text) {"),
    app.indexOf("function holdQueue("));
  assert.match(queue, /is a local action and does not/);
  assert.doesNotMatch(queue, /NO_ARG_SLASH/);
});

test("Settings documents it; DEMO scene staged and shot listed", () => {
  assert.match(html, /<kbd>\/undo \[count\|all\|status\]<\/kbd>/);
  assert.match(html, /refuses without being repeated and undoes nothing/);
  assert.match(app, /scene === "slash-strict"/);
  assert.match(app, /"\/undo typo", "\/redo draft words"/);
  assert.match(shots, /"stop-slash",\s*"slash-strict",\s*"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
