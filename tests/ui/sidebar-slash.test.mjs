/* Round 123 sidebar by typing: showing/hiding the sessions
 * sidebar was the ☰ button, Ctrl+B and a palette entry only,
 * so typing /sidebar went to the model as a prompt. Now
 * /sidebar [show|hide] drives it from the composer — bare
 * toggles, show/hide are explicit — through one setter
 * shared by slash, button, Ctrl+B, palette and session
 * search's unhide. Display only, nothing stored; an explicit
 * choice sets both layout classes so it survives resizing
 * across the 900px breakpoint. Parser and setter exercised
 * for real (stubbed DOM); wiring is static contract; the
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

const helperSrc = app.slice(app.indexOf("function parseSidebarSlash"),
  app.indexOf("/* The one way into the sidebar search"));

function harness(width) {
  const classes = new Set();
  const appEl = {
    classList: {
      contains: (c) => classes.has(c),
      toggle: (c, force) => {
        if (force) classes.add(c); else classes.delete(c);
      },
    },
  };
  const button = {
    attrs: {},
    setAttribute(k, v) { this.attrs[k] = v; },
  };
  const toasts = [];
  const win = { innerWidth: width };
  const make = new Function("document", "window", "$", "toast", "DEMO",
    helperSrc +
    "\nreturn { parseSidebarSlash, sidebarVisible," +
    " setSidebarVisible, toggleSidebar };");
  const api = make({ getElementById: () => appEl }, win,
    () => button, (msg) => toasts.push(msg), false);
  return { ...api, classes, button, toasts, win };
}

test("no argument toggles, like Ctrl+B and the button", () => {
  const h = harness(1280);
  assert.deepEqual(h.parseSidebarSlash(""), { action: "toggle" });
  assert.deepEqual(h.parseSidebarSlash("   "), { action: "toggle" });
  assert.deepEqual(h.parseSidebarSlash(null), { action: "toggle" });
});

test("show/hide are explicit, with plain aliases", () => {
  const h = harness(1280);
  for (const arg of ["show", "SHOW", "on", "expand", "open"]) {
    assert.deepEqual(h.parseSidebarSlash(arg), { action: "show" }, arg);
  }
  for (const arg of ["hide", "Hide", "off", "collapse", "close"]) {
    assert.deepEqual(h.parseSidebarSlash(arg), { action: "hide" }, arg);
  }
});

test("junk refuses with usage, unrepeated, changing nothing", () => {
  const h = harness(1280);
  for (const arg of ["frobnicate", "show please", "--locked"]) {
    const err = h.parseSidebarSlash(arg).error;
    assert.match(err, /\/sidebar takes status, show, hide or toggle/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
  }
});

test("explicit hide twice stays hidden; show reports already", () => {
  const h = harness(1280);
  assert.equal(h.sidebarVisible(), true);
  h.setSidebarVisible(false, true);
  assert.equal(h.sidebarVisible(), false);
  assert.equal(h.button.attrs["aria-pressed"], "false");
  assert.match(h.toasts.at(-1), /^Sidebar hidden/);
  h.setSidebarVisible(false, true);
  assert.equal(h.sidebarVisible(), false);
  assert.match(h.toasts.at(-1), /^Sidebar is already hidden/);
  h.setSidebarVisible(true, true);
  assert.equal(h.sidebarVisible(), true);
  assert.equal(h.button.attrs["aria-pressed"], "true");
  assert.match(h.toasts.at(-1), /^Sidebar shown/);
  h.setSidebarVisible(true, true);
  assert.match(h.toasts.at(-1), /^Sidebar is already shown/);
  assert.match(h.toasts.at(-1), /nothing is changed or stored/);
});

test("narrow windows hide by default; explicit choice survives resize", () => {
  const h = harness(800);
  assert.equal(h.sidebarVisible(), false);
  h.setSidebarVisible(true, false);
  assert.equal(h.sidebarVisible(), true);
  h.win.innerWidth = 1280; /* widen: still shown */
  assert.equal(h.sidebarVisible(), true);
  h.setSidebarVisible(false, false);
  h.win.innerWidth = 800; /* narrow again: still hidden */
  assert.equal(h.sidebarVisible(), false);
  assert.ok(h.classes.has("sidebar-hidden"));
  assert.ok(!h.classes.has("sidebar-open"));
  /* Toggle follows the width-aware state. */
  h.toggleSidebar(false);
  assert.equal(h.sidebarVisible(), true);
  assert.ok(h.classes.has("sidebar-open"));
  assert.ok(!h.classes.has("sidebar-hidden"));
});

test("built-ins, autocomplete info and palette are wired", () => {
  assert.match(app,
    /"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /sidebar: "Sessions sidebar/);
  assert.match(app,
    /add\("action", "Toggle sidebar", "Ctrl\+B \\u00b7 \/sidebar toggle",\s*\(\) => toggleSidebar\(false\)\)/);
  /* Custom-command precedence + queue refusal come from the
   * one BUILTIN_SLASH list, as for every built-in. */
  assert.match(app, /BUILTIN_SLASH\.includes\(slash\[1\]\.toLowerCase\(\)\)/);
});

test("one shared switch for slash, button, Ctrl+B and search", () => {
  assert.match(app, /function setSidebarVisible\(visible, announce\)/);
  assert.match(app, /case "sidebar": \{/);
  assert.match(app, /setSidebarVisible\(parsed\.action === "show", true\)/);
  assert.match(app,
    /\$\("toggle-sidebar"\)\.addEventListener\("click", \(\) =>\s*toggleSidebar\(false\)\)/);
  /* Ctrl+B clicks the button, so it shares the switch too. */
  assert.match(app, /\$\("toggle-sidebar"\)\.click\(\)/);
  /* Session search unhides through the setter, silently. */
  assert.match(app, /setSidebarVisible\(true, false\)/);
  /* No second class-flipping path remains. */
  assert.doesNotMatch(app, /classList\.toggle\(cls\)/);
  assert.doesNotMatch(app, /classList\.remove\("sidebar-hidden"\)/);
});

test("Settings documents it; DEMO scene runs the real handler", () => {
  assert.match(html, /<kbd>\/sidebar \[status\|show\|hide\|toggle\]<\/kbd>/);
  assert.match(html, /choice is not stored/);
  assert.match(html,
    /\/tasks \/todos \/search \/sidebar \/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "sidebar-slash"/);
  assert.match(app, /runBuiltinSlash\("\/sidebar frobnicate"\)/);
  assert.match(app, /runBuiltinSlash\("\/sidebar hide"\)/);
  assert.match(app, /runBuiltinSlash\("\/sidebar show"\)/);
  assert.match(shots,
    /"terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
