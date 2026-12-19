/* Round 125 worktree by typing: worktree sessions were the
 * sidebar panel only (New button, create form, clicking a
 * checkout, its ×), so typing /worktree went to the model
 * as a prompt. Now /worktree [list|new <name> [--base <ref>]
 * |open <name>|remove <name>] (alias /worktrees) drives the
 * same shared handlers from the composer; remove keeps its
 * confirms (no typed --force) and the main checkout is
 * never opened or removed here. Parser, resolver and report
 * exercised for real; wiring is static contract; the DEMO
 * scene exercises the real handler in check-ui.mjs.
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

const helperSrc = app.slice(app.indexOf("function parseWorktreeSlash"),
  app.indexOf("/* The one way to the create form"));
const make = new Function(helperSrc +
  "\nreturn { parseWorktreeSlash, resolveWorktreeTarget," +
  " worktreeListText };");
const h = make();

const TREES = [
  { path: "~/projects/parser", branch: "main", is_main: true,
    dirty_files: 1 },
  { path: "~/projects/parser.boc-worktrees/parser-experiment",
    branch: "boc/parser-experiment", is_main: false,
    dirty_files: 2 },
  { path: "~/projects/parser.boc-worktrees/docs-pass",
    branch: "boc/docs-pass", is_main: false, dirty_files: 0 },
];

test("bare/list/show refreshes; status is its own verb", () => {
  for (const arg of ["", "   ", null, "list", "show"]) {
    assert.deepEqual(h.parseWorktreeSlash(arg), { action: "list" },
      String(arg));
  }
  /* Round 162: status/report report the loaded listing. */
  for (const arg of ["status", "STATUS", "report"]) {
    assert.deepEqual(h.parseWorktreeSlash(arg),
      { action: "status" }, arg);
  }
});

test("new takes a multi-word name and one --base ref", () => {
  assert.deepEqual(h.parseWorktreeSlash("new fix parser"),
    { action: "new", name: "fix parser", base: null });
  assert.deepEqual(
    h.parseWorktreeSlash("create fix parser --base origin/main"),
    { action: "new", name: "fix parser", base: "origin/main" });
  assert.deepEqual(h.parseWorktreeSlash("new -- --locked idea"),
    { action: "new", name: "--locked idea", base: null });
});

test("new refuses empty, unslugifiable, overlong, bad flags", () => {
  for (const arg of ["new", "new !!!", "new --bogus x",
                     "new x --base", "new x --base a --base b"]) {
    const err = h.parseWorktreeSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /nothing was created|Nothing was created/);
    assert.ok(!err.includes("--bogus"), "flag must not be echoed");
  }
  assert.match(h.parseWorktreeSlash("new " + "x".repeat(81)).error,
    /81 characters; keep it under 80/);
  assert.match(
    h.parseWorktreeSlash("new x --base " + "r".repeat(121)).error,
    /121 characters; keep it under 120/);
});

test("open/remove take a name; no typed force, ever", () => {
  assert.deepEqual(h.parseWorktreeSlash("open docs pass"),
    { action: "open", target: "docs pass" });
  assert.deepEqual(h.parseWorktreeSlash("remove boc/docs-pass"),
    { action: "remove", target: "boc/docs-pass" });
  const force = h.parseWorktreeSlash("remove --force").error;
  assert.match(force, /second confirm dialog, never typed/);
  assert.match(h.parseWorktreeSlash("open").error,
    /Usage: \/worktree open/);
  assert.match(h.parseWorktreeSlash("remove").error,
    /Usage: \/worktree remove/);
});

test("unknown verb refuses with usage, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "prune", "delete x",
                     "~/secret/path"]) {
    const err = h.parseWorktreeSlash(arg).error;
    assert.match(err, /does not know that verb/);
    assert.match(err, /Usage: \/worktree/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
  }
});

test("resolver: exact branch/slug/folder, then unique substring", () => {
  for (const q of ["boc/docs-pass", "docs-pass", "DOCS PASS",
                   "docs"]) {
    assert.equal(h.resolveWorktreeTarget(q, TREES).worktree.branch,
      "boc/docs-pass", q);
  }
  assert.equal(h.resolveWorktreeTarget("main", TREES).worktree.is_main,
    true);
  const amb = h.resolveWorktreeTarget("boc", TREES).error;
  assert.match(amb, /matches 2 worktrees/);
  assert.match(amb, /Nothing was changed/);
  const unknown = h.resolveWorktreeTarget("secret-name", TREES).error;
  assert.match(unknown, /No listed worktree matches/);
  assert.match(unknown, /Known: main, boc\/parser-experiment/);
  assert.ok(!unknown.includes("secret-name"),
    "target must not be echoed");
});

test("report names checkouts, current, dirty, and the verbs", () => {
  const text = h.worktreeListText(
    { repo_root: "~/projects/parser", worktrees: TREES },
    "~/projects/parser.boc-worktrees/parser-experiment", true);
  assert.match(text, /Worktrees for ~\/projects\/parser: 3 checkout/);
  assert.match(text, /main \(main checkout, 1 changed\)/);
  assert.match(text, /boc\/parser-experiment \(current, 2 changed\)/);
  assert.match(text, /boc\/docs-pass \(clean\)/);
  assert.match(text, /not carried over/);
  assert.match(text, /remove <name> asks first/);
  assert.match(text, /Listing changes nothing/);
  assert.match(text, /DEMO: mock worktrees/);
  assert.match(h.worktreeListText({ error: "not a git repo" },
    null, false), /Worktrees unavailable: not a git repo/);
  assert.match(h.worktreeListText(null, null, false),
    /not been listed yet/);
});

test("built-ins, palette, shared guards, Settings, DEMO scene", () => {
  assert.match(app, /"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /worktree: "Git worktrees/);
  assert.match(app, /case "worktree": case "worktrees": \{/);
  assert.match(app, /add\("action", "List worktrees", "\/worktree list",/);
  assert.match(app,
    /add\("action", "Open worktree session…", "\/worktree open <name>"/);
  assert.match(app,
    /add\("action", "Remove worktree…", "\/worktree remove <name>"/);
  /* Palette form opener unhides the sidebar first. */
  assert.match(app, /function showWorktreeCreateForm\(\) \{\n {2}setSidebarVisible\(true, false\);/);
  assert.match(app, /\(\) => showWorktreeCreateForm\(\)\)/);
  /* Removal waits for a running turn in the shared handler,
   * so the × button cannot bypass it either. */
  assert.match(app,
    /Wait for the current turn to finish before removing a worktree/);
  /* Main checkout refused in the runner, both verbs. */
  assert.match(app, /is the main checkout/);
  assert.match(app, /never " \+\n {8}"removed here/);
  assert.match(html, /<kbd>\/worktree \[status\|list\|new\|open\|remove\]<\/kbd>/);
  assert.match(html, /no typed <kbd>--force<\/kbd>/);
  assert.match(html, /\/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "worktree-slash"/);
  assert.match(app, /runBuiltinSlash\("\/worktree frobnicate-secret"\)/);
  assert.match(app, /runWorktreeSlash\("open docs pass"\)/);
  assert.match(shots, /"project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
