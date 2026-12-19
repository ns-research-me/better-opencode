/* Round 151 diff status by typing: /diff [show|hide|<file>]
 * existed since round 118, but asking what was in the pane
 * meant opening it and reading by eye, and mid-turn it
 * refused to queue — exactly when reviewing a long turn's
 * edits matters. Now /diff [status|show|hide|toggle|<file>]
 * (bare still toggles) reports the loaded diff and
 * latest-edit review changing nothing, and every verb acts
 * immediately mid-turn like /sidebar. Display only; status
 * applies no hunk decision. Parser, status text and runner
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

const helperSrc = app.slice(app.indexOf("function parseDiffSlash"),
  app.indexOf("// ---------------------------------------------------------------- MCP catalog"));

function harness() {
  const pane = { hidden: false };
  const body = { scrollTop: 0, querySelectorAll: () => [],
    getBoundingClientRect: () => ({ top: 0 }) };
  const toasts = [];
  const state = {
    currentDiff: "diff --git a/src/main.rs b/src/main.rs\n" +
      "-old\n+new\n" +
      "diff --git a/src/parser.rs b/src/parser.rs\n-old\n+new\n",
    diffReview: { path: "src/main.rs",
      hunks: [{}, {}] },
    diffDecisions: [true, false],
  };
  const parseDiff = (text) => {
    const files = [];
    let adds = 0, dels = 0;
    for (const line of String(text || "").split("\n")) {
      if (line.startsWith("diff --git")) {
        const m = line.match(/ b\/(.+)$/);
        if (m && !files.includes(m[1])) files.push(m[1]);
      } else if (line.startsWith("+") && !line.startsWith("+++")) adds++;
      else if (line.startsWith("-") && !line.startsWith("---")) dels++;
    }
    return { files, adds, dels };
  };
  const make = new Function("$", "toast", "DEMO", "state",
    "parseDiff", "setDiffOpen",
    helperSrc +
    "\nreturn { parseDiffSlash, diffStatusText, runDiffSlash };");
  const api = make(
    (id) => (id === "diff-pane" ? pane : body),
    (msg) => toasts.push(msg), false, state, parseDiff,
    (open) => { pane.hidden = !open; });
  return { ...api, pane, toasts, state };
}
const FILES = ["src/main.rs", "src/parser.rs"];

test("bare still toggles; status/toggle are explicit verbs", () => {
  const h = harness();
  assert.deepEqual(h.parseDiffSlash("", FILES), { action: "toggle" });
  assert.deepEqual(h.parseDiffSlash(null, FILES), { action: "toggle" });
  for (const arg of ["status", "STATUS", "report"]) {
    assert.deepEqual(h.parseDiffSlash(arg, FILES),
      { action: "status" }, arg);
  }
  for (const arg of ["toggle", "switch", "flip"]) {
    assert.deepEqual(h.parseDiffSlash(arg, FILES),
      { action: "toggle" }, arg);
  }
  assert.deepEqual(h.parseDiffSlash("show", FILES), { action: "show" });
  assert.deepEqual(h.parseDiffSlash("hide", FILES), { action: "hide" });
  /* Status works with no diff yet (it reports that). */
  assert.deepEqual(h.parseDiffSlash("status", []), { action: "status" });
});

test("exact path wins over verbs; basename verb needs more path", () => {
  const h = harness();
  assert.deepEqual(h.parseDiffSlash("status", ["status", ...FILES]),
    { action: "jump", file: "status" });
  assert.deepEqual(h.parseDiffSlash("toggle", ["toggle"]),
    { action: "jump", file: "toggle" });
  /* src/status is reached by typing more of the path,
   * the same rule show/hide already had. */
  assert.deepEqual(h.parseDiffSlash("status", ["src/status"]),
    { action: "status" });
  assert.deepEqual(h.parseDiffSlash("src/status", ["src/status"]),
    { action: "jump", file: "src/status" });
});

test("unknown/ambiguous still refuse unrepeated, changing nothing", () => {
  const h = harness();
  const err = h.parseDiffSlash("secret-key.rs", FILES).error;
  assert.match(err, /No file in the current diff matches/);
  assert.ok(!err.includes("secret-key"), "argument must not be echoed");
  assert.equal(h.runDiffSlash("secret-key.rs"), false);
  assert.equal(h.pane.hidden, false);
  const amb = h.parseDiffSlash("rs", FILES).error;
  assert.match(amb, /matches 2 files/);
  const none = h.parseDiffSlash("src/main.rs", []).error;
  assert.match(none, /No diff to jump in yet/);
  assert.match(none, /\/diff status reports it/);
});

test("status text counts files, +/-, review and honest scope", () => {
  const h = harness();
  const open = h.diffStatusText({ open: true, files: FILES,
    adds: 2, dels: 2, hasDiff: true,
    review: { path: "src/main.rs", hunks: 2, rejected: 1 },
    demo: false });
  assert.match(open, /^Diff: open — 2 files \(\+2 −2\): src\/main\.rs, src\/parser\.rs\./);
  assert.match(open, /Latest-edit review loaded: src\/main\.rs, 2 hunks, 1 rejected/);
  assert.match(open, /status applies nothing/);
  assert.match(open, /\/diff hide is explicit/);
  assert.match(open, /Display only: nothing was fetched and no file was changed/);
  const hidden = h.diffStatusText({ open: false, files: FILES,
    adds: 2, dels: 2, hasDiff: true, review: null, demo: true });
  assert.match(hidden, /^Diff: hidden/);
  assert.match(hidden, /put away, not changed/);
  assert.match(hidden, /No latest-edit review is loaded \(that is not proof none exists/);
  assert.match(hidden, /\/diff show is explicit/);
  assert.match(hidden, /DEMO: mock diff/);
  const empty = h.diffStatusText({ open: false, files: [],
    adds: 0, dels: 0, hasDiff: false, review: null, demo: false });
  assert.match(empty, /no changes loaded yet/);
  assert.doesNotMatch(empty, /put away/);
  const many = h.diffStatusText({ open: true,
    files: Array.from({ length: 9 }, (_, i) => "src/f" + i + ".rs"),
    adds: 9, dels: 0, hasDiff: true,
    review: { path: "src/f0.rs", hunks: 1, rejected: 0 },
    demo: false });
  assert.match(many, /9 files \(\+9 −0\)/);
  assert.match(many, /… \(9 files\)/);
  assert.match(many, /1 hunk, 0 rejected/);
});

test("runner: status changes nothing, verbs share the pane", () => {
  const h = harness();
  assert.equal(h.runDiffSlash("status"), true);
  assert.equal(h.pane.hidden, false);
  assert.match(h.toasts.at(-1), /^Diff: open — 2 files/);
  assert.match(h.toasts.at(-1), /1 rejected/);
  assert.deepEqual(h.state.diffDecisions, [true, false]);
  assert.equal(h.runDiffSlash("hide"), true);
  assert.equal(h.pane.hidden, true);
  assert.equal(h.runDiffSlash("hide"), true);
  assert.match(h.toasts.at(-1), /already hidden/);
  assert.equal(h.runDiffSlash("status"), true);
  assert.equal(h.pane.hidden, true);
  assert.match(h.toasts.at(-1), /^Diff: hidden/);
  assert.equal(h.runDiffSlash("toggle"), true);
  assert.equal(h.pane.hidden, false);
  assert.equal(h.runDiffSlash(""), true);
  assert.equal(h.pane.hidden, true);
  assert.equal(h.runDiffSlash("show"), true);
  assert.equal(h.runDiffSlash("show"), true);
  assert.match(h.toasts.at(-1), /already open/);
});

test("mid-turn queue path runs every verb immediately", () => {
  assert.match(app, /Round 151: \/diff acts immediately mid-turn/);
  assert.match(app, /const diffMatch =\s*\/\^\\\/\(diff\)/);
  assert.match(app, /runDiffSlash\(diffMatch\[2\] \|\| ""\)/);
  /* Custom Markdown /diff still wins and queues verbatim. */
  assert.match(app,
    /cmd\.name\.toLowerCase\(\) === "diff"\)\) \{\s*const parsed = parseDiffSlash/);
  /* Invalid word keeps its text in the composer. */
  assert.match(app,
    /parsed\.error \+ " Your text stays in the composer\."/);
});

test("palette, autocomplete, Settings and DEMO scene wiring", () => {
  assert.match(app, /diff: "Diff pane/);
  assert.match(app,
    /status, show, hide, toggle, or a file name to jump to it \(display only, works mid-turn\)/);
  assert.match(app,
    /add\("action", "Toggle diff pane", "\/diff toggle",\s*\(\) => runDiffSlash\("toggle"\)\)/);
  assert.match(app,
    /add\("action", "Diff status \(files, \+\/- and review\)",\s*"\/diff status", \(\) => runDiffSlash\("status"\)\)/);
  assert.match(app, /case "diff": \{/);
  assert.match(app, /runDiffSlash\(rest\);/);
  assert.match(html,
    /<kbd>\/diff \[status\|show\|hide\|toggle\|file\]<\/kbd>/);
  assert.match(html, /immediately mid-turn<\/strong> like <kbd>\/sidebar<\/kbd>/);
  assert.match(html, /status applies no hunk decision/);
  assert.match(html, /\/tasks, \/find, \/sidebar, \/diff, \/terminal, \/mcp status\/hide, \/permissions status\/hide, \/settings status\/hide, \/usage status\/hide, \/connect status, \/model status\/switch and \/variant status\/level and \/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
  assert.match(app, /scene === "diff-status"/);
  assert.match(app, /queueSubmit\("\/diff show"\)/);
  assert.match(app, /queueSubmit\("\/diff status"\)/);
  assert.match(shots, /"sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
