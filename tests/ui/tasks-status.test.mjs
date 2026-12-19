/* Round 148 tasks status by typing: /tasks [show|hide]
 * (round 111) had no status — asking how far the agent had
 * got meant toggling the panel and flipping it back — it
 * refused mid-turn, exactly when checking progress on a
 * long turn matters, and hiding twice claimed "hidden"
 * again just because tasks existed. Now /tasks
 * [status|show|hide|toggle] (alias /todos): bare still
 * toggles, status counts by status and names the panel
 * state (shown / collapsed / hidden / armed-but-empty /
 * unavailable are different facts), every verb immediate
 * mid-turn. Parser and status text exercised for real;
 * wiring is static contract; the DEMO scene exercises the
 * real handlers in check-ui.mjs. UI-only, no core/CLI/shell
 * change; the shell remains uncompiled on this VM (missing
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

/* tasksStatusText reads TODO_GLYPHS (unknown status counts
 * as pending, as renderTodos renders it), so extract both. */
const glyphSrc = app.slice(app.indexOf("const TODO_GLYPHS"),
  app.indexOf("function renderTodos"));
const helperSrc = app.slice(app.indexOf("function parseTasksSlash"),
  app.indexOf("function runTasksSlash"));
const make = new Function(glyphSrc + "\n" + helperSrc +
  "\nreturn { parseTasksSlash, tasksStatusText };");
const n = make();

const TODOS = [
  { content: "a", status: "completed", priority: "high" },
  { content: "b", status: "completed", priority: "medium" },
  { content: "c", status: "in_progress", priority: "high" },
  { content: "d", status: "pending", priority: "medium" },
  { content: "e", status: "cancelled", priority: "low" },
  { content: "f", status: "mystery", priority: "medium" },
];

test("bare toggles; status/show/hide/toggle explicit", () => {
  assert.deepEqual(n.parseTasksSlash(""), { action: "toggle" });
  for (const arg of ["toggle", "flip", "TOGGLE"]) {
    assert.deepEqual(n.parseTasksSlash(arg),
      { action: "toggle" }, arg);
  }
  for (const arg of ["status", "report", "check", "STATUS"]) {
    assert.deepEqual(n.parseTasksSlash(arg),
      { action: "status" }, arg);
  }
  for (const arg of ["show", "on", "expand", "open"]) {
    assert.deepEqual(n.parseTasksSlash(arg),
      { action: "show" }, arg);
  }
  for (const arg of ["hide", "off", "collapse", "close"]) {
    assert.deepEqual(n.parseTasksSlash(arg),
      { action: "hide" }, arg);
  }
});

test("edit-shaped and extra words refuse, unrepeated", () => {
  for (const arg of ["add ship it-secret", "done 2-secret",
      "clear", "show please", "status quo", "--yes"]) {
    const err = n.parseTasksSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err,
      /Usage: \/tasks \[status\|show\|hide\|toggle\]/);
    assert.match(err, /agent-maintained and\s+read-only here/);
    assert.match(err, /cannot\s+add, edit or tick off/);
    assert.match(err, /todo_write/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes("secret"), "words must not be echoed");
    assert.ok(!err.includes("ship"), "words must not be echoed");
  }
});

test("status counts by status, panel state named", () => {
  const shown = n.tasksStatusText({ todos: TODOS,
    panelOpen: true, collapsed: false, hasSession: true,
    demo: false });
  /* Unknown status counts as pending, as it renders. */
  assert.match(shown, /^Task list: 2 of 6 done; 1 in progress, 2 pending, 1 cancelled, 1 high-priority still open\./);
  assert.match(shown, /panel is shown/);
  assert.match(shown, /read-only here; status changed nothing/);
  assert.ok(!shown.includes("DEMO"));
  const collapsed = n.tasksStatusText({ todos: TODOS,
    panelOpen: true, collapsed: true, hasSession: true,
    demo: true });
  assert.match(collapsed, /open but the list is collapsed/);
  assert.match(collapsed, /\/tasks show uncollapses it/);
  assert.match(collapsed, /DEMO: mock tasks, nothing is stored/);
  const hidden = n.tasksStatusText({ todos: TODOS,
    panelOpen: false, collapsed: true, hasSession: true });
  assert.match(hidden, /panel is hidden/);
  assert.match(hidden, /\/tasks show brings it back/);
});

test("empty, no-session and unavailable are distinct", () => {
  const armed = n.tasksStatusText({ todos: [],
    panelOpen: true, hasSession: true });
  assert.match(armed, /No tasks yet in this session/);
  assert.match(armed, /panel is armed and will appear/);
  const disarmed = n.tasksStatusText({ todos: [],
    panelOpen: false, hasSession: true });
  assert.match(disarmed, /panel is hidden/);
  assert.match(disarmed, /\/tasks show arms it/);
  const none = n.tasksStatusText({ todos: TODOS,
    panelOpen: true, hasSession: false });
  assert.match(none, /No session is open yet/);
  assert.ok(!none.includes("2 of 6"),
    "no session must not report a stale list");
  const unavailable = n.tasksStatusText({ todos: [],
    panelOpen: true, hasSession: true, unavailable: true });
  assert.match(unavailable, /unavailable in this build/);
  assert.match(unavailable, /not the same as an empty list/);
});

test("hide twice says already; armed show says already", () => {
  const fn = app.slice(app.indexOf("function setTaskPanel"),
    app.indexOf("async function refreshTodos"));
  /* The round-111 toast claimed "hidden" whenever tasks
   * existed, even when the panel was already hidden. */
  assert.match(fn, /const wasOpen = state\.todoPanelOpen;/);
  assert.match(fn, /wasOpen\s*\?\s*"Task list hidden" : "Task list is already hidden"/);
  assert.ok(!fn.includes("wasVisible || state.todos.length"));
  assert.match(fn, /Already armed: /);
  /* Showing still uncollapses and reports progress. */
  assert.match(fn, /panel\.classList\.remove\("collapsed"\)/);
  assert.match(fn, /Task list is already shown/);
});

test("every verb acts immediately mid-turn, custom wins", () => {
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.match(queue, /tasksMatch/);
  assert.match(queue, /\/\^\\\/\(tasks\|todos\)/);
  assert.match(queue,
    /tasksMatch\[1\]\.toLowerCase\(\)/);
  assert.match(queue, /runTasksSlash\(tasksMatch\[2\] \|\| ""\)/);
  /* Before the permission refusal and the generic
   * does-not-queue refusal, like /theme. */
  assert.ok(queue.indexOf("tasksMatch") <
    queue.indexOf("Answer the permission prompt first"));
  assert.ok(queue.indexOf("tasksMatch") <
    queue.indexOf("is a local action and does not"));
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "tasks": case "todos": \{/);
  assert.match(app, /runTasksSlash\(rest\);/);
  assert.match(app,
    /tasks: "Task list . bare toggles; status, show, hide or toggle/);
  assert.match(app,
    /todos: "Task list . bare toggles; status, show, hide or toggle/);
  assert.match(app,
    /"Toggle task panel", "\/tasks toggle"/);
  assert.match(app,
    /"Task list status \(progress\)", "\/tasks status"/);
  assert.match(html,
    /<kbd>\/tasks \[status\|show\|hide\|toggle\]<\/kbd>/);
  assert.match(html, /armed-but-empty/);
  assert.match(html, /immediately mid-turn/);
  assert.match(app, /scene === "tasks-status"/);
  assert.match(shots, /"theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
