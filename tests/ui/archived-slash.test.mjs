/* Round 139 archived by typing: the archived sessions sat
 * behind the sidebar's Archived (n) toggle only, so typing
 * /archived went to the model as a billed prompt, and with
 * the sidebar hidden there was no typed way to bring the
 * section back. Now /archived [status|show|hide|toggle]
 * drives that section from the composer (bare shows).
 * Display only — nothing archived, unarchived or deleted,
 * choice not stored. Parser and status text exercised for
 * real; wiring is static contract; the DEMO scene exercises
 * the real handlers in check-ui.mjs. UI-only: no core/CLI/
 * shell change (shell still uncompiled on this VM — missing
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

const helperSrc = app.slice(app.indexOf("function parseArchivedSlash"),
  app.indexOf("function setShowArchived"));
const make = new Function(helperSrc +
  "\nreturn { parseArchivedSlash, archivedStatusText };");
const n = make();

test("bare, show and list expand the section", () => {
  for (const arg of ["", "   ", null, "show", "SHOW",
                     " list ", "open", "expand", "on"]) {
    assert.deepEqual(n.parseArchivedSlash(arg),
      { action: "show" }, String(arg));
  }
});

test("hide, toggle and status are explicit", () => {
  for (const arg of ["hide", "close", "collapse", "off"]) {
    assert.deepEqual(n.parseArchivedSlash(arg),
      { action: "hide" }, arg);
  }
  for (const arg of ["toggle", "switch"]) {
    assert.deepEqual(n.parseArchivedSlash(arg),
      { action: "toggle" }, arg);
  }
  for (const arg of ["status", "report", "count"]) {
    assert.deepEqual(n.parseArchivedSlash(arg),
      { action: "status" }, arg);
  }
});

test("unknown and extra words refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "show please",
                     "hide now", "delete", "all", "--yes"]) {
    const err = n.parseArchivedSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/archived/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes("secret"), "word must not be echoed");
  }
});

test("status counts hidden archived sessions honestly", () => {
  const text = n.archivedStatusText(
    { total: 2, shown: false, activeArchived: false,
      sidebarVisible: true }, { demo: true });
  assert.match(text, /2 archived sessions, section hidden/);
  assert.match(text, /behind Archived \(2\)/);
  assert.match(text, /skipped by Ctrl\+Alt/);
  assert.match(text, /\/search still finds them/);
  assert.match(text, /DEMO: mock sessions, nothing persists/);
  assert.ok(!text.includes("open session, which stays"));
});

test("status names the open-session and sidebar exceptions", () => {
  const hidden = n.archivedStatusText(
    { total: 1, shown: false, activeArchived: true,
      sidebarVisible: true }, {});
  assert.match(hidden, /1 archived session, section hidden/);
  assert.match(hidden, /except this open session/);
  const shown = n.archivedStatusText(
    { total: 3, shown: true, activeArchived: false,
      sidebarVisible: false }, {});
  assert.match(shown, /3 archived sessions, section shown/);
  assert.match(shown, /sidebar itself is hidden/);
  assert.match(shown, /cycling includes them while shown/);
  assert.ok(!shown.includes("DEMO"));
});

test("status states display-only, unstored scope", () => {
  const text = n.archivedStatusText(
    { total: 2, shown: true, activeArchived: false,
      sidebarVisible: true }, {});
  assert.match(text, /Display only/);
  assert.match(text,
    /archives, unarchives and deletes nothing/);
  assert.match(text, /choice is not stored/);
  assert.match(text, /restart hides the section again/);
});

test("empty status explains there is no section to show", () => {
  const text = n.archivedStatusText({ total: 0 }, {});
  assert.match(text, /No archived sessions/);
  assert.match(text, /no Archived section to show/);
  assert.match(text, /\/archive puts this session away/);
  assert.match(text, /Display only/);
});

test("mid-turn path, shared switch, palette, Settings, DEMO", () => {
  /* queueSubmit runs every verb immediately, before the
   * typo guard, and a custom Markdown /archived still wins. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.ok(queue.includes("\\/(archived)"));
  assert.match(queue, /cmd\.name\.toLowerCase\(\) === "archived"/);
  assert.ok(queue.indexOf('"(archived)"') <
    queue.indexOf("refuseSlashTypo(text)"));
  assert.match(app, /"drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /archived: "Archived sessions in the sidebar/);
  assert.match(app, /case "archived": \{/);
  /* One shared switch: sidebar toggle, slash and palette. */
  assert.match(app,
    /toggle\.addEventListener\("click", \(\) => \{\n      setShowArchived\(!state\.showArchived\);/);
  assert.match(app, /function setShowArchived\(show\)/);
  assert.match(app, /state\.renamingSessionId/);
  assert.match(app,
    /"Archived sessions status", "\/archived status"/);
  assert.match(app, /"Show archived sessions \(" \+ archivedTotal/);
  assert.match(html,
    /<kbd>\/archived \[status\|show\|hide\|toggle\]<\/kbd>/);
  assert.match(html, /Display only<\/strong> — showing or hiding/);
  assert.match(html, /\/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "archived-slash"/);
  assert.match(shots, /"jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
