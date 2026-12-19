/* Round 111 tasks by typing (status/mid-turn round 148,
 * tasks-status.test.mjs): the task panel was a top-bar
 * button and a palette entry only, so typing /tasks went to
 * the model as a prompt. Now /tasks [show|hide] (alias
 * /todos) shows/hides the panel through the one shared
 * setTaskPanel switch. The list itself stays agent-maintained
 * and read-only here: an edit-shaped argument refuses instead
 * of pretending the composer can add or tick off a task, and
 * hiding changes nothing in the stored list. Parser exercised
 * for real by extracting it; wiring is static contract; the
 * DEMO scene exercises the real handler in check-ui.mjs.
 * UI-only: no core/CLI/shell change (shell still uncompiled
 * on this VM — missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseTasksSlash"),
  app.indexOf("function tasksStatusText"));
const parse = new Function(helperSrc + "\nreturn parseTasksSlash;")();

test("no argument toggles, like /details and the button", () => {
  assert.deepEqual(parse(""), { action: "toggle" });
  assert.deepEqual(parse("   "), { action: "toggle" });
  assert.deepEqual(parse(null), { action: "toggle" });
});

test("show/hide are explicit, with plain aliases", () => {
  for (const arg of ["show", "SHOW", "on", "expand", "open"]) {
    assert.deepEqual(parse(arg), { action: "show" }, arg);
  }
  for (const arg of ["hide", "Hide", "off", "collapse", "close"]) {
    assert.deepEqual(parse(arg), { action: "hide" }, arg);
  }
});

test("edit-shaped arguments refuse: the list is read-only here", () => {
  for (const arg of ["add ship it", "done 2", "clear", "edit x"]) {
    const err = parse(arg).error;
    assert.match(err, /agent-maintained and\s+read-only here/);
    assert.match(err, /cannot add, edit or tick off/);
    assert.match(err, /todo_write/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
  }
});

test("junk refuses with usage, unrepeated", () => {
  const err = parse("frobnicate").error;
  assert.match(err, /Usage: \/tasks \[status\|show\|hide\|toggle\]/);
  assert.ok(!err.includes("frobnicate"));
});

test("built-ins, autocomplete info and palette are wired", () => {
  assert.match(app, /"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /tasks: "Task list/);
  assert.match(app, /todos: "Task list/);
  assert.match(app,
    /add\("action", "Toggle task panel", "\/tasks toggle", \(\) => runBuiltinSlash\("\/tasks"\)\)/);
  /* Custom-command precedence + queue refusal come from the
   * one BUILTIN_SLASH list, as for every built-in. */
  assert.match(app, /BUILTIN_SLASH\.includes\(slash\[1\]\.toLowerCase\(\)\)/);
});

test("one shared switch for button, palette and slash", () => {
  assert.match(app, /function setTaskPanel\(open, announce\)/);
  assert.match(app, /case "tasks": case "todos": \{/);
  assert.match(app, /runTasksSlash\(rest\);/);
  assert.match(app, /setTaskPanel\(parsed\.action === "toggle"/);
  assert.match(app, /\$\("toggle-tasks"\)\.addEventListener\("click"/);
  /* Opening uncollapses; an empty list is named, not faked. */
  assert.match(app, /panel\.classList\.remove\("collapsed"\)/);
  assert.match(app, /the panel will appear when it does/);
  assert.match(app, /hiding changes " \+\s*"nothing in the stored list/);
});

test("progress is reported from the real list, DEMO labelled", () => {
  assert.match(app, /done \+ " of " \+\s*state\.todos\.length \+ " done \(agent-maintained, "/);
  assert.match(app, /DEMO: mock tasks, nothing is stored/);
  assert.match(app, /Task list is already shown/);
  assert.match(app, /Task list is already hidden/);
});

test("Settings documents it; DEMO scene runs the real handler", () => {
  assert.match(html, /<kbd>\/tasks \[status\|show\|hide\|toggle\]<\/kbd>/);
  assert.match(html, /agent-maintained and read-only here/);
  assert.match(html, /\/delete \/stop \/permissions \/tasks \/todos \/search \/sidebar \/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "tasks-slash"/);
  assert.match(app, /runBuiltinSlash\("\/tasks add ship it"\)/);
  assert.match(app, /runBuiltinSlash\("\/tasks hide"\)/);
  assert.match(app, /runBuiltinSlash\("\/tasks show"\)/);
  assert.match(shots, /"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
