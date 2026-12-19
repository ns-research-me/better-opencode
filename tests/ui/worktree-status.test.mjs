/* Round 162 worktree status by typing: status existed
 * as a word (round 125) but meant list — it refreshed
 * the listing, unhid the sidebar, and mid-turn every
 * /worktree verb refused to queue, exactly when
 * checking the checkouts beside a long turn matters.
 * Now /worktree [status|list|new|open|remove] (alias
 * /worktrees): status/report report only the listing
 * already loaded (dirty counts as of that listing, a
 * running turn's edits not in them), refreshing
 * nothing, re-reading no git state, unhiding nothing
 * and changing nothing, and act immediately mid-turn;
 * bare/list/show still refresh and unhide, new/open/
 * remove still create/switch/delete, and all four
 * wait mid-turn with text kept. Parser, status text
 * and runner exercised for real; wiring is static
 * contract; the DEMO scene exercises the real handler
 * in check-ui.mjs. UI-only: no core/CLI/shell change
 * (shell still uncompiled on this VM — missing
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
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(app.indexOf("function parseWorktreeSlash"),
  app.indexOf("/* Pinned first, archived last"));

const TREES = [
  { path: "~/projects/parser", branch: "main", is_main: true,
    dirty_files: 1 },
  { path: "~/projects/parser.boc-worktrees/parser-experiment",
    branch: "boc/parser-experiment", is_main: false,
    dirty_files: 2 },
  { path: "~/projects/parser.boc-worktrees/docs-pass",
    branch: "boc/docs-pass", is_main: false, dirty_files: 0 },
];
const DTO = { repo_root: "~/projects/parser", worktrees: TREES,
  error: null };

function harness(opts = {}) {
  const state = {
    worktrees: opts.dto === undefined ? DTO : opts.dto,
    caps: { worktrees: opts.caps ?? null },
    turnInFlight: !!opts.turnRunning,
    sending: !!opts.turnRunning,
    promptQueue: opts.queue || [],
  };
  const session = opts.session === undefined
    ? { project_path: "~/projects/parser" } : opts.session;
  const toasts = [];
  const announced = [];
  let refreshes = 0;
  let unhides = 0;
  const make = new Function("state", "toast", "announce",
    "DEMO", "activeSession", "sessionProjectPath",
    "refreshWorktrees", "setSidebarVisible", "$",
    "createWorktreeSession", "openWorktree", "removeWorktree",
    helperSrc +
    "\nreturn { parseWorktreeSlash, worktreeStatusText," +
    " runWorktreeSlash };");
  const api = make(state,
    (msg) => toasts.push(msg),
    (msg) => announced.push(msg), !!opts.demo,
    () => session,
    (s) => (s ? s.project_path : null),
    async () => { refreshes += 1; state.worktrees = DTO;
      return true; },
    () => { unhides += 1; },
    () => ({ scrollIntoView() {} }),
    async () => {}, async () => {}, async () => {});
  return { ...api, state, toasts, announced,
    refreshes: () => refreshes, unhides: () => unhides };
}

test("status/report are verbs; bare/list/show unchanged", () => {
  const h = harness();
  for (const arg of ["status", "STATUS", " report "]) {
    assert.deepEqual(h.parseWorktreeSlash(arg),
      { action: "status" }, arg);
  }
  for (const arg of ["", "   ", null, "list", "show"]) {
    assert.deepEqual(h.parseWorktreeSlash(arg),
      { action: "list" }, String(arg));
  }
  /* Only the exact single words are verbs. */
  const err = h.parseWorktreeSlash("status please").error;
  assert.match(err, /Usage: \/worktree \[status \| list/);
  assert.ok(!err.includes("status please"),
    "argument must not be echoed");
});

test("status text: counts, current, dirty as last listed", () => {
  const h = harness();
  const text = h.worktreeStatusText(DTO,
    "~/projects/parser", true, {});
  assert.match(text,
    /^Worktree status for ~\/projects\/parser: 3 checkouts \(1 main, 2 linked\);/);
  assert.match(text, /current is main \(main checkout\)/);
  assert.match(text,
    /as last listed, 2 checkouts had 3 changed files \(main 1, boc\/parser-experiment 2\), 1 clean, 0 missing/);
  assert.match(text,
    /Status only reports the listing already loaded/);
  assert.match(text, /refreshes nothing, re-reads no git state/);
  assert.match(text, /dirty counts are as of that listing/);
  assert.match(text, /\/worktree list is the refresh\./);
  assert.match(text, /DEMO: mock worktrees/);
  assert.ok(!text.includes("queued prompt"));
  assert.ok(!text.includes("waits until"));
});

test("status text: not listed, error, unavailable, empty", () => {
  const h = harness();
  assert.match(h.worktreeStatusText(null, null, false, {}),
    /have not been listed yet in this run \u2014 that is not proof none exist/);
  assert.match(
    h.worktreeStatusText({ error: "not a git repo" },
      null, false, {}),
    /unavailable as last listed: not a git repo/);
  assert.match(
    h.worktreeStatusText(null, null, false,
      { unavailable: true }),
    /has no worktree commands yet \u2014 that is not proof no worktrees exist/);
  assert.match(
    h.worktreeStatusText({ worktrees: [] }, null, false, {}),
    /No worktrees were reported in the listing already loaded/);
});

test("status text: current elsewhere, missing, detached", () => {
  const h = harness();
  const dto = { repo_root: "~/projects/parser", worktrees: [
    { path: "~/projects/parser", branch: "main",
      is_main: true, dirty_files: 0 },
    { path: "~/projects/gone", branch: null, detached: true,
      is_main: false, dirty_files: null },
  ] };
  const text = h.worktreeStatusText(dto,
    "~/elsewhere", false, {});
  assert.match(text, /2 checkouts \(1 main, 1 linked\)/);
  assert.match(text,
    /current session folder is not among the listed checkouts/);
  assert.match(text,
    /0 checkouts had 0 changed files, 1 clean, 1 missing/);
  assert.match(h.worktreeStatusText(dto, null, false, {}),
    /no session folder to mark current/);
  const wt = h.worktreeStatusText(DTO,
    "~/projects/parser.boc-worktrees/docs-pass", false, {});
  assert.match(wt, /current is boc\/docs-pass;/);
});

test("status text: mid-turn waits named, queued unaffected", () => {
  const h = harness();
  const text = h.worktreeStatusText(DTO,
    "~/projects/parser", false,
    { turnRunning: true, queued: 2 });
  assert.match(text,
    /waits until this turn finishes, as do new, open and remove/);
  assert.match(text,
    /2 queued prompts are unaffected \u2014 they send in the session they were queued under/);
  const one = h.worktreeStatusText(DTO,
    "~/projects/parser", false, { queued: 1 });
  assert.match(one,
    /1 queued prompt is unaffected \u2014 it sends in the session it was queued under/);
});

test("runner: status refreshes/unhides nothing, announces", async () => {
  const h = harness({ demo: true });
  assert.equal(await h.runWorktreeSlash("status"), true);
  assert.match(h.toasts.at(-1), /Worktree status for/);
  assert.equal(h.announced.at(-1), h.toasts.at(-1));
  assert.equal(h.refreshes(), 0);
  assert.equal(h.unhides(), 0);
  assert.equal(h.state.worktrees, DTO);
  assert.equal(await h.runWorktreeSlash("report"), true);
  assert.equal(await h.runWorktreeSlash("frobnicate-secret"),
    false);
  assert.ok(!h.toasts.at(-1).includes("frobnicate"));
  assert.equal(h.refreshes(), 0);
});

test("runner: not-listed and list still refreshes", async () => {
  const h = harness({ dto: null });
  assert.equal(await h.runWorktreeSlash("status"), true);
  assert.match(h.toasts.at(-1), /not been listed yet/);
  assert.equal(h.refreshes(), 0);
  assert.equal(await h.runWorktreeSlash("list"), true);
  assert.equal(h.refreshes(), 1);
  assert.equal(h.unhides(), 1);
  assert.match(h.toasts.at(-1), /3 checkout\(s\)/);
});

test("runner: mid-turn state reaches the report", async () => {
  const h = harness({ turnRunning: true, queue: [{}] });
  assert.equal(await h.runWorktreeSlash("status"), true);
  assert.match(h.toasts.at(-1),
    /waits until this turn finishes/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected/);
  assert.equal(h.refreshes(), 0);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app,
    /Round 162: \/worktree \(alias \/worktrees\) status/);
  assert.match(app, /const worktreeMatch =/);
  assert.match(app,
    /case "worktree": case "worktrees": \{[\s\S]*?runWorktreeSlash\(rest\)/);
  assert.match(app,
    /add\("action", "Worktree status", "\/worktree status"/);
  assert.match(app,
    /worktree: "Git worktrees \\u2014 status reports the loaded list \(works mid-turn\)/);
  assert.match(app,
    /worktrees: "Git worktrees \\u2014 status reports the loaded list \(works mid-turn\)/);
  assert.match(html,
    /<kbd>\/worktree \[status\|list\|new\|open\|remove\]<\/kbd>/);
  assert.match(html, /dirty counts <strong>as of that listing<\/strong>/);
  assert.match(html,
    /\/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "worktree-status"/);
  assert.match(app, /queueSubmit\("\/worktree status"\)/);
  assert.match(app, /queueSubmit\("\/worktrees report"\)/);
  assert.match(checks, /scene=worktree-status/);
  assert.match(shots,
    /"language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
