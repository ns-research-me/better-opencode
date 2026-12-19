/* Round 152 terminal status by typing: /terminal
 * [show|hide|new [title]|clear|<tab>] existed since round
 * 119, but asking which tabs exist, which is active and
 * whether its shell has exited meant opening the panel and
 * reading the tab strip by eye, and mid-turn it refused to
 * queue — exactly when checking on a shell beside a long
 * turn matters. Now /terminal
 * [status|show|hide|toggle|new [title]|clear|<tab>] (bare
 * still toggles) reports the tabs already there changing
 * nothing, and every verb acts immediately mid-turn like
 * /diff. Status opens/spawns/clears/kills nothing, sends
 * no command and repeats no output. Parser, status text
 * and runner exercised for real (stubbed DOM); wiring is
 * static contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM — missing
 * webkit2gtk/gtk). Run: node --test "tests/ui/*.test.mjs" */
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

/* Parser + status + runner, skipping openNewTerminalTab
 * between them (the harness stubs the spawn path). */
const helperSrc = app.slice(app.indexOf("function parseTerminalSlash"),
    app.indexOf("/* The one way to spawn a tab")) +
  app.slice(app.indexOf("/* Pure status report (round 152)"),
    app.indexOf("async function terminalSubmit"));

function harness() {
  const panel = { hidden: false };
  const input = { focus() {} };
  const toasts = [];
  const state = {
    terminals: [
      { id: "t1", title: "Terminal 1", alive: true,
        cwd: "/home/user/project", history: ["secret-cmd"] },
      { id: "t2", title: "tests", alive: true,
        cwd: "/home/user/project", history: [] },
      { id: "t3", title: "server", alive: false,
        cwd: "/home/user/project", history: [] },
    ],
    activeTerminalId: "t2",
  };
  const cleared = [];
  const make = new Function("$", "toast", "DEMO", "state",
    "activeTerminal", "setTerminalOpen", "openNewTerminalTab",
    "activateTerminal", "termClear",
    helperSrc +
    "\nreturn { parseTerminalSlash, terminalStatusText," +
    " runTerminalSlash };");
  const api = make(
    (id) => (id === "terminal-panel" ? panel : input),
    (msg) => toasts.push(msg), false, state,
    () => state.terminals.find(
      (t) => t.id === state.activeTerminalId) ||
      state.terminals[0] || null,
    async (open) => { panel.hidden = !open; },
    async (title) => {
      const tab = { id: "t" + (state.terminals.length + 1),
        title: title || "Terminal", alive: true, cwd: "",
        history: [] };
      state.terminals.push(tab);
      state.activeTerminalId = tab.id;
      panel.hidden = false;
      return tab;
    },
    (id) => { state.activeTerminalId = id; },
    (tab) => cleared.push(tab.id));
  return { ...api, panel, toasts, state, cleared };
}
const TABS = [
  { title: "Terminal 1", alive: true },
  { title: "tests", alive: true },
  { title: "server", alive: false },
];

test("bare still toggles; status/toggle are explicit verbs", () => {
  const h = harness();
  assert.deepEqual(h.parseTerminalSlash("", TABS),
    { action: "toggle" });
  assert.deepEqual(h.parseTerminalSlash(null, TABS),
    { action: "toggle" });
  for (const arg of ["status", "STATUS", "report"]) {
    assert.deepEqual(h.parseTerminalSlash(arg, TABS),
      { action: "status" }, arg);
  }
  for (const arg of ["toggle", "switch", "flip"]) {
    assert.deepEqual(h.parseTerminalSlash(arg, TABS),
      { action: "toggle" }, arg);
  }
  assert.deepEqual(h.parseTerminalSlash("show", TABS),
    { action: "show" });
  assert.deepEqual(h.parseTerminalSlash("hide", TABS),
    { action: "hide" });
  /* Status works with no tabs yet (it reports that). */
  assert.deepEqual(h.parseTerminalSlash("status", []),
    { action: "status" });
});

test("exact title wins over verbs; containing title needs more", () => {
  const h = harness();
  assert.deepEqual(
    h.parseTerminalSlash("status", [{ title: "status", alive: true }]),
    { action: "select", index: 0 });
  assert.deepEqual(
    h.parseTerminalSlash("toggle", [{ title: "toggle", alive: true }]),
    { action: "select", index: 0 });
  /* A title merely containing the verb word is reached by
   * typing more of it, the rule show/hide already had. */
  assert.deepEqual(
    h.parseTerminalSlash("status",
      [{ title: "status-server", alive: true }]),
    { action: "status" });
  assert.deepEqual(
    h.parseTerminalSlash("status-server",
      [{ title: "status-server", alive: true }]),
    { action: "select", index: 0 });
  const dup = [{ title: "status", alive: true },
    { title: "status", alive: true }];
  assert.match(h.parseTerminalSlash("status", dup).error,
    /exact title of 2 tabs/);
});

test("unknown/ambiguous/close still refuse unrepeated", async () => {
  const h = harness();
  const err = h.parseTerminalSlash("secret-key-tab", TABS).error;
  assert.match(err, /No terminal tab matches/);
  assert.ok(!err.includes("secret-key"),
    "argument must not be echoed");
  assert.equal(await h.runTerminalSlash("secret-key-tab"), false);
  assert.equal(h.panel.hidden, false);
  assert.equal(h.state.terminals.length, 3);
  assert.match(h.parseTerminalSlash("close", TABS).error,
    /could mean hide the panel or kill/);
  const none = h.parseTerminalSlash("tests", []).error;
  assert.match(none, /No terminal tabs yet/);
  assert.match(none, /\/terminal status reports the panel/);
});

test("status text lists tabs, active, exited and honest scope", () => {
  const h = harness();
  const open = h.terminalStatusText({ open: true, tabs: TABS,
    activeIndex: 1, demo: false });
  assert.match(open,
    /^Terminal: open — 3 tabs, active tab 2 of 3 “tests” \(shell running\)\. Tabs: 1\. Terminal 1, 2\. tests \(active\), 3\. server \(exited\)\./);
  assert.match(open, /\/terminal hide is explicit/);
  assert.match(open,
    /nothing was opened, spawned, cleared or killed, no command was sent, and no output is repeated here/);
  const hidden = h.terminalStatusText({ open: false,
    tabs: [{ title: "logs", alive: false, cwd: "/srv/app" }],
    activeIndex: 0, demo: true });
  assert.match(hidden, /^Terminal: hidden — 1 tab, active tab 1 of 1/);
  assert.match(hidden, /shell exited; its output stays readable/);
  assert.match(hidden, /in \/srv\/app/);
  assert.match(hidden, /put away, not killed/);
  assert.match(hidden, /\/terminal show is explicit/);
  assert.match(hidden, /DEMO: mock tabs, echo only/);
  const empty = h.terminalStatusText({ open: false, tabs: [],
    activeIndex: -1, demo: false });
  assert.match(empty, /no tabs yet/);
  assert.doesNotMatch(empty, /put away/);
  const many = h.terminalStatusText({ open: true,
    tabs: Array.from({ length: 9 }, (_, i) =>
      ({ title: "tab" + i, alive: true })),
    activeIndex: 8, demo: false });
  assert.match(many, /9 tabs, active tab 9 of 9/);
  assert.match(many, /… \(9 tabs\)/);
  const longCwd = h.terminalStatusText({ open: true,
    tabs: [{ title: "x", alive: true, cwd: "/" + "a".repeat(100) }],
    activeIndex: 0, demo: false });
  assert.ok(!longCwd.includes("a".repeat(90)),
    "cwd must be capped");
});

test("runner: status changes nothing, verbs share the panel", async () => {
  const h = harness();
  assert.equal(await h.runTerminalSlash("status"), true);
  assert.equal(h.panel.hidden, false);
  assert.equal(h.state.terminals.length, 3);
  assert.equal(h.state.activeTerminalId, "t2");
  assert.match(h.toasts.at(-1), /^Terminal: open — 3 tabs/);
  assert.ok(!h.toasts.at(-1).includes("secret-cmd"),
    "history/output must not be repeated");
  assert.equal(await h.runTerminalSlash("hide"), true);
  assert.equal(h.panel.hidden, true);
  assert.equal(await h.runTerminalSlash("hide"), true);
  assert.match(h.toasts.at(-1), /already hidden/);
  assert.match(h.toasts.at(-1), /\/terminal status reports/);
  assert.equal(await h.runTerminalSlash("status"), true);
  assert.equal(h.panel.hidden, true);
  assert.match(h.toasts.at(-1), /^Terminal: hidden/);
  assert.equal(await h.runTerminalSlash("toggle"), true);
  assert.equal(h.panel.hidden, false);
  assert.equal(await h.runTerminalSlash(""), true);
  assert.equal(h.panel.hidden, true);
  assert.equal(await h.runTerminalSlash("show"), true);
  assert.equal(await h.runTerminalSlash("show"), true);
  assert.match(h.toasts.at(-1), /already open/);
  assert.equal(await h.runTerminalSlash("new logs"), true);
  assert.equal(h.state.terminals.length, 4);
  assert.equal(h.state.activeTerminalId, "t4");
  assert.equal(await h.runTerminalSlash("clear"), true);
  assert.deepEqual(h.cleared, ["t4"]);
});

test("mid-turn queue path runs every verb immediately", () => {
  assert.match(app, /Round 152: \/terminal acts immediately mid-turn/);
  assert.match(app, /const terminalMatch =\s*\/\^\\\/\(terminal\)/);
  assert.match(app,
    /runTerminalSlash\(terminalMatch\[2\] \|\| ""\)/);
  /* Custom Markdown /terminal still wins and queues verbatim. */
  assert.match(app,
    /cmd\.name\.toLowerCase\(\) === "terminal"\)\) \{\s*const parsed = parseTerminalSlash/);
  /* Invalid word keeps its text in the composer. */
  assert.match(app,
    /parsed\.error \+ " Your text stays in the composer\."/);
});

test("palette, autocomplete, Settings and DEMO scene wiring", () => {
  assert.match(app, /terminal: "Terminal panel/);
  assert.match(app,
    /bare toggles; status, show, hide, toggle, new \[title\], clear, or a tab name\/number \(works mid-turn\)/);
  assert.match(app,
    /add\("action", "Toggle terminal", "Ctrl\+` \\u00b7 \/terminal toggle",\s*\(\) => runTerminalSlash\("toggle"\)/);
  assert.match(app,
    /add\("action", "Terminal status \(tabs and shells\)",\s*"\/terminal status", \(\) => runTerminalSlash\("status"\)/);
  assert.match(app, /case "terminal": \{/);
  assert.match(app, /runTerminalSlash\(rest\)/);
  assert.match(html,
    /<kbd>\/terminal \[status\|show\|hide\|toggle\|new\|clear\|tab\]<\/kbd>/);
  assert.match(html,
    /immediately mid-turn<\/strong> like <kbd>\/diff<\/kbd>/);
  assert.match(html, /repeats no output/);
  assert.match(html, /\/sidebar, \/diff, \/terminal, \/mcp status\/hide, \/permissions status\/hide, \/settings status\/hide, \/usage status\/hide, \/connect status, \/model status\/switch and \/variant status\/level and \/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
  assert.match(app, /scene === "terminal-status"/);
  assert.match(app, /queueSubmit\("\/terminal show"\)/);
  assert.match(app, /queueSubmit\("\/terminal status"\)/);
  assert.match(shots, /"diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
