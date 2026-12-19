/* Round 150 sidebar status by typing: /sidebar [show|hide]
 * existed since round 123, but asking whether it was shown
 * meant toggling it and toggling back, and mid-turn it
 * refused to queue — exactly when reaching for another
 * session matters. Now /sidebar [status|show|hide|toggle]
 * (bare still toggles) reports the layout and width
 * default changing nothing, and every verb acts
 * immediately mid-turn like /find. Display only, choice
 * still not stored. Parser, status text and runner
 * exercised for real (stubbed DOM); wiring is static
 * contract; the DEMO scene exercises the real handler in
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

const helperSrc = app.slice(app.indexOf("function parseSidebarSlash"),
  app.indexOf("/* The one way into the sidebar search"));

function harness(width) {
  const classes = new Set();
  const appEl = { classList: {
    contains: (c) => classes.has(c),
    toggle: (c, force) => {
      if (force) classes.add(c); else classes.delete(c);
    } } };
  const button = { attrs: {},
    setAttribute(k, v) { this.attrs[k] = v; } };
  const toasts = [];
  const win = { innerWidth: width };
  const make = new Function("document", "window", "$", "toast", "DEMO",
    helperSrc +
    "\nreturn { parseSidebarSlash, sidebarStatusText," +
    " runSidebarSlash, sidebarVisible };");
  const api = make({ getElementById: () => appEl }, win,
    () => button, (msg) => toasts.push(msg), false);
  return { ...api, classes, button, toasts, win };
}

test("bare still toggles; status/toggle are explicit verbs", () => {
  const h = harness(1280);
  assert.deepEqual(h.parseSidebarSlash(""), { action: "toggle" });
  assert.deepEqual(h.parseSidebarSlash(null), { action: "toggle" });
  for (const arg of ["status", "STATUS", "report"]) {
    assert.deepEqual(h.parseSidebarSlash(arg),
      { action: "status" }, arg);
  }
  for (const arg of ["toggle", "switch", "flip"]) {
    assert.deepEqual(h.parseSidebarSlash(arg),
      { action: "toggle" }, arg);
  }
  assert.deepEqual(h.parseSidebarSlash("show"), { action: "show" });
  assert.deepEqual(h.parseSidebarSlash("hide"), { action: "hide" });
});

test("junk and extra words refuse unrepeated, changing nothing", () => {
  const h = harness(1280);
  for (const arg of ["frobnicate", "show please", "status now",
                     "--locked"]) {
    const err = h.parseSidebarSlash(arg).error;
    assert.match(err, /\/sidebar takes status, show, hide or toggle/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
    assert.equal(h.runSidebarSlash(arg), false);
    assert.equal(h.sidebarVisible(), true);
  }
});

test("status text names state, width default and honest scope", () => {
  const h = harness(1280);
  const wide = h.sidebarStatusText(
    { visible: true, narrow: false, demo: false });
  assert.match(wide, /^Sidebar: shown/);
  assert.match(wide, /wide \(over 900px\).*shown by default/);
  assert.match(wide, /survives resizing/);
  assert.match(wide, /not stored.*restart starts from the width default/);
  assert.match(wide, /\/sidebar hide is explicit/);
  assert.match(wide, /Display only/);
  const narrow = h.sidebarStatusText(
    { visible: false, narrow: true, demo: true });
  assert.match(narrow, /^Sidebar: hidden/);
  assert.match(narrow, /put away, not changed/);
  assert.match(narrow, /narrow \(900px or under\).*hidden by default/);
  assert.match(narrow, /\/sidebar show is explicit/);
  assert.match(narrow, /DEMO: mock sessions/);
  /* Never claims default-vs-explicit provenance. */
  assert.doesNotMatch(wide + narrow, /you (hid|showed)|explicit choice is in force/);
});

test("runner: status changes nothing, verbs share the setter", () => {
  const h = harness(1280);
  assert.equal(h.runSidebarSlash("status"), true);
  assert.equal(h.sidebarVisible(), true);
  assert.match(h.toasts.at(-1), /^Sidebar: shown/);
  assert.equal(h.runSidebarSlash("hide"), true);
  assert.equal(h.sidebarVisible(), false);
  assert.equal(h.button.attrs["aria-pressed"], "false");
  assert.equal(h.runSidebarSlash("status"), true);
  assert.equal(h.sidebarVisible(), false);
  assert.match(h.toasts.at(-1), /^Sidebar: hidden/);
  assert.equal(h.runSidebarSlash("toggle"), true);
  assert.equal(h.sidebarVisible(), true);
  assert.equal(h.runSidebarSlash(""), true);
  assert.equal(h.sidebarVisible(), false);
});

test("mid-turn queue path runs every verb immediately", () => {
  assert.match(app, /Round 150: \/sidebar acts immediately mid-turn/);
  assert.match(app,
    /const sidebarMatch =\s*\/\^\\\/\(sidebar\)/);
  assert.match(app, /runSidebarSlash\(sidebarMatch\[2\] \|\| ""\)/);
  /* Custom Markdown /sidebar still wins and queues verbatim. */
  assert.match(app,
    /cmd\.name\.toLowerCase\(\) === "sidebar"\)\) \{\s*const parsed = parseSidebarSlash/);
  /* Invalid word keeps its text in the composer. */
  assert.match(app,
    /parsed\.error \+ " Your text stays in the composer\."/);
});

test("palette, autocomplete and case wiring", () => {
  assert.match(app, /sidebar: "Sessions sidebar/);
  assert.match(app, /status, show, hide or toggle follows \(display only, works mid-turn\)/);
  assert.match(app,
    /add\("action", "Toggle sidebar", "Ctrl\+B \\u00b7 \/sidebar toggle"/);
  assert.match(app,
    /add\("action", "Sidebar status \(sessions sidebar\)",\s*"\/sidebar status", \(\) => runSidebarSlash\("status"\)\)/);
  assert.match(app, /case "sidebar": \{/);
  assert.match(app, /runSidebarSlash\(rest\);/);
});

test("Settings documents it; DEMO scene runs the real handler", () => {
  assert.match(html,
    /<kbd>\/sidebar \[status\|show\|hide\|toggle\]<\/kbd>/);
  assert.match(html, /immediately mid-turn<\/strong> like <kbd>\/find<\/kbd>/);
  assert.match(html, /choice is not stored/);
  assert.match(html, /\/tasks, \/find, \/sidebar, \/diff, \/terminal, \/mcp status\/hide, \/permissions status\/hide, \/settings status\/hide, \/usage status\/hide, \/connect status, \/model status\/switch and \/variant status\/level and \/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
  assert.match(app, /scene === "sidebar-status"/);
  assert.match(app, /queueSubmit\("\/sidebar show"\)/);
  assert.match(app, /queueSubmit\("\/sidebar status"\)/);
  assert.match(shots, /"find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
