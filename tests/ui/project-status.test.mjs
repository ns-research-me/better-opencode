/* Round 161 project folder status by typing: status
 * existed as a word (round 124) but mid-turn every
 * /project verb refused to queue — exactly when
 * checking which folder a long turn's tools are rooted
 * in matters. Now /project [status|show|pick] (alias
 * /folder): status/report (and bare/show/where) report
 * the binding already here and act immediately
 * mid-turn, checking nothing on disk (the folder may
 * have moved; not verified here), contacting no
 * provider and changing nothing; pick/change wait
 * mid-turn with text kept, because retargeting would
 * move the ground under the running turn's tools, and
 * queued prompts capture no folder. Parser, status
 * text and runner exercised for real; wiring is static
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

const helperSrc = app.slice(app.indexOf("function parseProjectSlash"),
  app.indexOf("/* Round 123: /sidebar"));

function harness(opts = {}) {
  const state = {
    pendingProjectPath: opts.pending ?? null,
    turnInFlight: !!opts.turnRunning,
    sending: !!opts.turnRunning,
    promptQueue: opts.queue || [],
  };
  const session = opts.session === undefined
    ? { project_path: "~/projects/parser" } : opts.session;
  const toasts = [];
  const announced = [];
  let picks = 0;
  const make = new Function("state", "toast", "announce",
    "DEMO", "activeSession", "pickProjectFolder", "errText",
    helperSrc +
    "\nreturn { parseProjectSlash, projectStatusText," +
    " runProjectSlash };");
  const api = make(state,
    (msg) => toasts.push(msg),
    (msg) => announced.push(msg), !!opts.demo,
    () => session,
    async () => { picks += 1; },
    (err) => String(err));
  return { ...api, state, toasts, announced,
    picks: () => picks };
}

test("status/report are verbs; bare/show/where unchanged", () => {
  const h = harness();
  for (const arg of ["", "   ", null, "show", "STATUS",
                     " report ", "where"]) {
    assert.deepEqual(h.parseProjectSlash(arg),
      { action: "show" }, String(arg));
  }
  for (const arg of ["pick", "PICK", "change", "choose"]) {
    assert.deepEqual(h.parseProjectSlash(arg),
      { action: "pick" }, arg);
  }
  /* Only the exact single words are verbs. */
  const err = h.parseProjectSlash("status please").error;
  assert.match(err, /Usage: \/project \[status\|show\|pick\]/);
  assert.ok(!err.includes("status please"),
    "argument must not be echoed");
});

test("typed paths and junk refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["~/secret/path", "/etc/passwd",
                     "sk-fakefakefake", "pick please"]) {
    const err = h.parseProjectSlash(arg).error;
    assert.match(err, /a typed path is not/, arg);
    assert.match(err, /not repeated here/, arg);
    assert.match(err, /Nothing was changed/, arg);
    assert.ok(!err.includes(arg), arg + " echoed");
  }
});

test("status text: binding, checks-nothing scope, pick tail", () => {
  const h = harness();
  const text = h.projectStatusText(
    { project_path: "~/projects/parser" }, null, true, {});
  assert.match(text, /^Project folder: ~\/projects\/parser\./);
  assert.match(text, /retargets this session/);
  assert.match(text, /transcript stays, no files move/);
  assert.match(text,
    /Status only reports the binding already here/);
  assert.match(text, /checks nothing on disk/);
  assert.match(text, /may have moved or been deleted/);
  assert.match(text, /not verified here/);
  assert.match(text, /contacts no provider and changes nothing/);
  assert.match(text, /DEMO: mock path/);
  assert.ok(!text.includes("queued prompt"));
  assert.ok(!text.includes("A turn is running"));
});

test("status text: worktree, no folder, pending, none invented", () => {
  const h = harness();
  const wt = h.projectStatusText({
    project_path: "~/projects/parser.boc-worktrees/exp",
    worktree_repo: "~/projects/parser",
    worktree_branch: "boc/exp",
  }, null, false, {});
  assert.match(wt, /bound to worktree boc\/exp/);
  assert.match(wt, /picking another folder clears that binding/);
  assert.match(wt, /checkout and branch stay on disk/);
  assert.match(h.projectStatusText({}, null, false, {}),
    /no project folder reported yet/);
  assert.match(h.projectStatusText(null, "/tmp/next", false, {}),
    /Project folder for the next session: \/tmp\/next\./);
  assert.match(h.projectStatusText(null, null, false, {}),
    /No session is open and no project folder is picked yet/);
});

test("status text: mid-turn root kept, queued capture none", () => {
  const h = harness();
  const text = h.projectStatusText(
    { project_path: "~/projects/parser" }, null, false,
    { turnRunning: true, queued: 2 });
  assert.match(text, /A turn is running/);
  assert.match(text, /keeps the folder its tools started in/);
  assert.match(text, /\/project pick waits until it finishes/);
  assert.match(text, /2 queued prompts capture no folder/);
  assert.match(text, /in force when they send/);
  const one = h.projectStatusText(
    { project_path: "~/projects/parser" }, null, false,
    { queued: 1 });
  assert.match(one, /1 queued prompt captures no folder/);
  assert.match(one, /it roots in the session folder/);
});

test("runner: status reports+announces, pick delegates, junk no", () => {
  const h = harness({ demo: true });
  assert.equal(h.runProjectSlash("status"), true);
  assert.match(h.toasts.at(-1),
    /Project folder: ~\/projects\/parser/);
  assert.equal(h.announced.at(-1), h.toasts.at(-1));
  assert.equal(h.picks(), 0);
  assert.equal(h.runProjectSlash("report"), true);
  assert.equal(h.runProjectSlash("pick"), true);
  assert.equal(h.picks(), 1);
  assert.equal(h.runProjectSlash("~/secret/path"), false);
  assert.ok(!h.toasts.at(-1).includes("secret"));
  assert.equal(h.picks(), 1);
});

test("runner: mid-turn state reaches the report", () => {
  const h = harness({ turnRunning: true, queue: [{}] });
  assert.equal(h.runProjectSlash("status"), true);
  assert.match(h.toasts.at(-1), /A turn is running/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt captures no folder/);
  assert.equal(h.picks(), 0);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app, /Round 161: \/project \(alias \/folder\) status/);
  assert.match(app, /const projectMatch =/);
  assert.match(app,
    /case "project": case "folder": \{[\s\S]*?runProjectSlash\(rest\);/);
  assert.match(app,
    /add\("action", "Project folder status", "\/project status"/);
  assert.match(app,
    /project: "Project folder — status\/show reports it \(works mid-turn\)/);
  assert.match(app,
    /folder: "Project folder — status\/show reports it \(works mid-turn\)/);
  assert.match(html,
    /<kbd>\/project \[status\|show\|pick\]<\/kbd>/);
  assert.match(html, /checks nothing on disk/);
  assert.match(html,
    /\/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "project-status"/);
  assert.match(app, /queueSubmit\("\/project status"\)/);
  assert.match(app, /queueSubmit\("\/folder report"\)/);
  assert.match(checks, /scene=project-status/);
  assert.match(shots,
    /"variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
